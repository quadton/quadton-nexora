from datetime import datetime

from fastapi import APIRouter, Depends, HTTPException, Request, Response, status
from sqlalchemy import and_, or_, select
from sqlalchemy.orm import Session

from ..config import Settings
from ..deps import AuthContext, get_db, get_settings
from ..models import ActivityEvent, Friendship, Profile, User, utcnow
from ..profile_images import (
    IMAGE_KIND_LABEL,
    ProfileImageError,
    image_http_error,
    size_message,
    validate_image_bytes,
)
from ..ratelimit import ip_rate_limit, user_rate_limit
from ..schemas import ActivityOut, FriendRequestCreate, FriendshipOut, ProfileOut, ProfileUpdate, UserPublic

router = APIRouter(tags=["social"])
require_api_limit = user_rate_limit("api")
public_ip_limit = ip_rate_limit("api")


def _image_url(settings: Settings, user_id: str, kind: str, data: bytes | None, updated_at: datetime | None) -> str | None:
    if data is None:
        return None
    version = int(updated_at.timestamp()) if updated_at is not None else 0
    return f"{settings.api_prefix}/users/{user_id}/{kind}?v={version}"


def profile_out(profile: Profile, settings: Settings) -> ProfileOut:
    return ProfileOut(
        user_id=profile.user_id,
        bio=profile.bio,
        avatar_color=profile.avatar_color,
        visibility=profile.visibility,
        share_playtime=profile.share_playtime,
        share_achievements=profile.share_achievements,
        share_activity=profile.share_activity,
        share_collections=profile.share_collections,
        avatar_url=_image_url(settings, profile.user_id, "avatar", profile.avatar_data, profile.avatar_updated_at),
        banner_url=_image_url(settings, profile.user_id, "banner", profile.banner_data, profile.banner_updated_at),
        avatar_updated_at=profile.avatar_updated_at,
        banner_updated_at=profile.banner_updated_at,
        updated_at=profile.updated_at,
    )


def _public_user(db: Session, user: User, settings: Settings) -> UserPublic:
    profile = db.get(Profile, user.id)
    return UserPublic(
        id=user.id,
        display_name=user.display_name,
        is_verified_publisher=user.is_verified_publisher,
        avatar_color=profile.avatar_color if profile else "#60466F",
        avatar_url=(
            _image_url(settings, user.id, "avatar", profile.avatar_data, profile.avatar_updated_at)
            if profile
            else None
        ),
    )


def _pair_filter(user_a: str, user_b: str):
    return or_(
        and_(Friendship.requester_id == user_a, Friendship.addressee_id == user_b),
        and_(Friendship.requester_id == user_b, Friendship.addressee_id == user_a),
    )


def _are_friends(db: Session, user_a: str, user_b: str) -> bool:
    return (
        db.scalar(select(Friendship.id).where(_pair_filter(user_a, user_b), Friendship.status == "accepted"))
        is not None
    )


def _friendship_out(db: Session, row: Friendship, viewer_id: str, settings: Settings) -> FriendshipOut:
    other_id = row.addressee_id if row.requester_id == viewer_id else row.requester_id
    other = db.get(User, other_id)
    if other is None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="User not found")
    return FriendshipOut(
        id=row.id,
        user=_public_user(db, other, settings),
        status=row.status,
        direction="outgoing" if row.requester_id == viewer_id else "incoming",
        created_at=row.created_at,
        updated_at=row.updated_at,
    )


def _profile_image_response(profile: Profile | None, kind: str) -> Response:
    data = None
    content_type = None
    updated_at = None
    if profile is not None:
        if kind == "avatar":
            data, content_type, updated_at = profile.avatar_data, profile.avatar_content_type, profile.avatar_updated_at
        else:
            data, content_type, updated_at = profile.banner_data, profile.banner_content_type, profile.banner_updated_at
    if profile is None or data is None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail=f"No {IMAGE_KIND_LABEL[kind].lower()} is set for this user")
    headers = {"Cache-Control": "public, max-age=300", "X-Content-Type-Options": "nosniff"}
    if updated_at is not None:
        headers["ETag"] = f'"{kind}-{int(updated_at.timestamp())}"'
    return Response(content=data, media_type=content_type or "image/png", headers=headers)


async def _store_profile_image(
    kind: str,
    request: Request,
    auth: AuthContext,
    db: Session,
    settings: Settings,
) -> ProfileOut:
    max_bytes = settings.max_avatar_bytes if kind == "avatar" else settings.max_banner_bytes
    declared = request.headers.get("content-length")
    if declared is not None:
        try:
            if int(declared) > max_bytes:
                error = ProfileImageError(size_message(kind, max_bytes))
                raise image_http_error(error, kind=kind, max_bytes=max_bytes)
        except ValueError:
            pass
    body = await request.body()
    try:
        content_type = validate_image_bytes(
            body,
            request.headers.get("content-type"),
            kind=kind,
            max_bytes=max_bytes,
        )
    except ProfileImageError as exc:
        raise image_http_error(exc, kind=kind, max_bytes=max_bytes) from None
    profile = db.get(Profile, auth.user.id)
    if profile is None:
        profile = Profile(user_id=auth.user.id)
        db.add(profile)
    now = utcnow()
    if kind == "avatar":
        profile.avatar_data = body
        profile.avatar_content_type = content_type
        profile.avatar_updated_at = now
    else:
        profile.banner_data = body
        profile.banner_content_type = content_type
        profile.banner_updated_at = now
    profile.updated_at = now
    db.commit()
    return profile_out(profile, settings)


@router.get("/users/{user_id}/profile")
def get_public_profile(
    user_id: str,
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> dict:
    target = db.get(User, user_id)
    profile = db.get(Profile, user_id)
    if target is None or profile is None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="User not found")
    is_self = target.id == auth.user.id
    friendship = db.scalar(select(Friendship).where(_pair_filter(auth.user.id, target.id)))
    is_friend = friendship is not None and friendship.status == "accepted"
    if is_self:
        relationship = "self"
    elif is_friend:
        relationship = "friends"
    elif friendship is not None and friendship.status == "pending":
        relationship = "outgoing" if friendship.requester_id == auth.user.id else "incoming"
    else:
        relationship = "none"
    can_view = is_self or profile.visibility == "public" or (profile.visibility == "friends" and is_friend)
    response = {
        "user": _public_user(db, target, settings).model_dump(by_alias=True),
        "relationship": relationship,
        "restricted": not can_view,
    }
    if can_view:
        response["profile"] = profile_out(profile, settings).model_dump(by_alias=True)
    return response


@router.patch("/me/profile", response_model=ProfileOut)
def update_my_profile(
    payload: ProfileUpdate,
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> ProfileOut:
    profile = db.get(Profile, auth.user.id)
    if profile is None:
        profile = Profile(user_id=auth.user.id)
        db.add(profile)
    changes = payload.model_dump(exclude_unset=True)
    for field in ("bio", "avatar_color", "visibility", "share_playtime", "share_achievements", "share_activity", "share_collections"):
        if field in changes:
            setattr(profile, field, changes[field])
    if "display_name" in changes:
        display_name = (changes["display_name"] or "").strip()
        if not display_name:
            raise HTTPException(status_code=status.HTTP_422_UNPROCESSABLE_ENTITY, detail="Display name must not be blank")
        auth.user.display_name = display_name
        auth.user.updated_at = utcnow()
    now = utcnow()
    profile.updated_at = now
    db.commit()
    return profile_out(profile, settings)


@router.put("/me/profile/avatar", response_model=ProfileOut)
async def upload_avatar(
    request: Request,
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> ProfileOut:
    """Upload a PNG, JPEG, or WebP avatar as the raw request body. Cap: NEXORA_MAX_AVATAR_BYTES."""
    return await _store_profile_image("avatar", request, auth, db, settings)


@router.delete("/me/profile/avatar", response_model=ProfileOut)
def remove_avatar(
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> ProfileOut:
    profile = db.get(Profile, auth.user.id)
    if profile is None:
        profile = Profile(user_id=auth.user.id)
        db.add(profile)
    now = utcnow()
    profile.avatar_data = None
    profile.avatar_content_type = None
    profile.avatar_updated_at = None
    profile.updated_at = now
    db.commit()
    return profile_out(profile, settings)


@router.put("/me/profile/banner", response_model=ProfileOut)
async def upload_banner(
    request: Request,
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> ProfileOut:
    """Upload a PNG, JPEG, or WebP banner as the raw request body. Cap: NEXORA_MAX_BANNER_BYTES."""
    return await _store_profile_image("banner", request, auth, db, settings)


@router.delete("/me/profile/banner", response_model=ProfileOut)
def remove_banner(
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> ProfileOut:
    profile = db.get(Profile, auth.user.id)
    if profile is None:
        profile = Profile(user_id=auth.user.id)
        db.add(profile)
    now = utcnow()
    profile.banner_data = None
    profile.banner_content_type = None
    profile.banner_updated_at = None
    profile.updated_at = now
    db.commit()
    return profile_out(profile, settings)


@router.get("/users/{user_id}/avatar")
def get_user_avatar(
    user_id: str,
    db: Session = Depends(get_db),
    _limit: None = Depends(public_ip_limit),
) -> Response:
    """Serves the uploaded avatar, or 404 when none is set (clients fall back to avatarColor)."""
    return _profile_image_response(db.get(Profile, user_id), "avatar")


@router.get("/users/{user_id}/banner")
def get_user_banner(
    user_id: str,
    db: Session = Depends(get_db),
    _limit: None = Depends(public_ip_limit),
) -> Response:
    """Serves the uploaded banner, or 404 when none is set."""
    return _profile_image_response(db.get(Profile, user_id), "banner")


@router.post("/friends/requests", response_model=FriendshipOut, status_code=status.HTTP_201_CREATED)
def send_friend_request(
    payload: FriendRequestCreate,
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> FriendshipOut:
    if payload.addressee_id == auth.user.id:
        raise HTTPException(status_code=status.HTTP_422_UNPROCESSABLE_ENTITY, detail="You cannot add yourself")
    addressee = db.get(User, payload.addressee_id)
    if addressee is None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="User not found")
    existing = db.scalar(select(Friendship).where(_pair_filter(auth.user.id, addressee.id)))
    if existing is not None:
        raise HTTPException(status_code=status.HTTP_409_CONFLICT, detail="A friendship or request already exists")
    now = utcnow()
    row = Friendship(requester_id=auth.user.id, addressee_id=addressee.id, status="pending", created_at=now, updated_at=now)
    db.add(row)
    db.commit()
    return _friendship_out(db, row, auth.user.id, settings)


@router.get("/friends", response_model=list[FriendshipOut])
def list_friendships(
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> list[FriendshipOut]:
    rows = db.scalars(
        select(Friendship)
        .where(or_(Friendship.requester_id == auth.user.id, Friendship.addressee_id == auth.user.id))
        .order_by(Friendship.updated_at.desc())
    ).all()
    return [_friendship_out(db, row, auth.user.id, settings) for row in rows]


@router.post("/friends/requests/{friendship_id}/accept", response_model=FriendshipOut)
def accept_friend_request(
    friendship_id: str,
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> FriendshipOut:
    row = db.get(Friendship, friendship_id)
    if row is None or row.addressee_id != auth.user.id:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Friend request not found")
    if row.status != "pending":
        raise HTTPException(status_code=status.HTTP_409_CONFLICT, detail="Friend request is not pending")
    row.status = "accepted"
    row.updated_at = utcnow()
    db.commit()
    return _friendship_out(db, row, auth.user.id, settings)


@router.delete("/friends/{friendship_id}", status_code=status.HTTP_204_NO_CONTENT)
def remove_friendship(
    friendship_id: str,
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
) -> Response:
    row = db.get(Friendship, friendship_id)
    if row is None or auth.user.id not in (row.requester_id, row.addressee_id):
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Friendship not found")
    db.delete(row)
    db.commit()
    return Response(status_code=status.HTTP_204_NO_CONTENT)


@router.get("/feed", response_model=list[ActivityOut])
def activity_feed(
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
    settings: Settings = Depends(get_settings),
) -> list[ActivityOut]:
    friend_rows = db.scalars(
        select(Friendship).where(
            or_(Friendship.requester_id == auth.user.id, Friendship.addressee_id == auth.user.id),
            Friendship.status == "accepted",
        )
    ).all()
    friend_ids = {row.addressee_id if row.requester_id == auth.user.id else row.requester_id for row in friend_rows}
    actor_ids = friend_ids | {auth.user.id}

    allowed_actors: set[str] = set()
    for actor_id in actor_ids:
        profile = db.get(Profile, actor_id)
        if profile is None or not profile.share_activity:
            continue
        if actor_id == auth.user.id or profile.visibility in ("friends", "public"):
            allowed_actors.add(actor_id)
    if not allowed_actors:
        return []

    events = db.scalars(
        select(ActivityEvent)
        .where(ActivityEvent.user_id.in_(allowed_actors))
        .order_by(ActivityEvent.created_at.desc())
        .limit(50)
    ).all()
    users: dict[str, UserPublic] = {}
    result: list[ActivityOut] = []
    for event in events:
        if event.user_id not in users:
            user = db.get(User, event.user_id)
            if user is None:
                continue
            users[event.user_id] = _public_user(db, user, settings)
        result.append(ActivityOut(id=event.id, user=users[event.user_id], kind=event.kind, payload=event.payload, created_at=event.created_at))
    return result
