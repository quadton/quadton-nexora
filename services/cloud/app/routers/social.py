from fastapi import APIRouter, Depends, HTTPException, Response, status
from sqlalchemy import and_, or_, select
from sqlalchemy.orm import Session

from ..deps import AuthContext, get_auth, get_db
from ..models import ActivityEvent, Friendship, Profile, User, utcnow
from ..schemas import ActivityOut, FriendRequestCreate, FriendshipOut, ProfileOut, ProfileUpdate, UserPublic

router = APIRouter(tags=["social"])


def _public_user(db: Session, user: User) -> UserPublic:
    profile = db.get(Profile, user.id)
    return UserPublic(
        id=user.id,
        display_name=user.display_name,
        is_verified_publisher=user.is_verified_publisher,
        avatar_color=profile.avatar_color if profile else "#60466F",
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


def _friendship_out(db: Session, row: Friendship, viewer_id: str) -> FriendshipOut:
    other_id = row.addressee_id if row.requester_id == viewer_id else row.requester_id
    other = db.get(User, other_id)
    if other is None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="User not found")
    return FriendshipOut(
        id=row.id,
        user=_public_user(db, other),
        status=row.status,
        direction="outgoing" if row.requester_id == viewer_id else "incoming",
        created_at=row.created_at,
        updated_at=row.updated_at,
    )


@router.get("/users/{user_id}/profile")
def get_public_profile(user_id: str, auth: AuthContext = Depends(get_auth), db: Session = Depends(get_db)) -> dict:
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
        "user": _public_user(db, target).model_dump(by_alias=True),
        "relationship": relationship,
        "restricted": not can_view,
    }
    if can_view:
        response["profile"] = ProfileOut.model_validate(profile).model_dump(by_alias=True)
    return response


@router.patch("/me/profile", response_model=ProfileOut)
def update_my_profile(payload: ProfileUpdate, auth: AuthContext = Depends(get_auth), db: Session = Depends(get_db)) -> ProfileOut:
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
    return ProfileOut.model_validate(profile)


@router.post("/friends/requests", response_model=FriendshipOut, status_code=status.HTTP_201_CREATED)
def send_friend_request(payload: FriendRequestCreate, auth: AuthContext = Depends(get_auth), db: Session = Depends(get_db)) -> FriendshipOut:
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
    return _friendship_out(db, row, auth.user.id)


@router.get("/friends", response_model=list[FriendshipOut])
def list_friendships(auth: AuthContext = Depends(get_auth), db: Session = Depends(get_db)) -> list[FriendshipOut]:
    rows = db.scalars(
        select(Friendship)
        .where(or_(Friendship.requester_id == auth.user.id, Friendship.addressee_id == auth.user.id))
        .order_by(Friendship.updated_at.desc())
    ).all()
    return [_friendship_out(db, row, auth.user.id) for row in rows]


@router.post("/friends/requests/{friendship_id}/accept", response_model=FriendshipOut)
def accept_friend_request(friendship_id: str, auth: AuthContext = Depends(get_auth), db: Session = Depends(get_db)) -> FriendshipOut:
    row = db.get(Friendship, friendship_id)
    if row is None or row.addressee_id != auth.user.id:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Friend request not found")
    if row.status != "pending":
        raise HTTPException(status_code=status.HTTP_409_CONFLICT, detail="Friend request is not pending")
    row.status = "accepted"
    row.updated_at = utcnow()
    db.commit()
    return _friendship_out(db, row, auth.user.id)


@router.delete("/friends/{friendship_id}", status_code=status.HTTP_204_NO_CONTENT)
def remove_friendship(friendship_id: str, auth: AuthContext = Depends(get_auth), db: Session = Depends(get_db)) -> Response:
    row = db.get(Friendship, friendship_id)
    if row is None or auth.user.id not in (row.requester_id, row.addressee_id):
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Friendship not found")
    db.delete(row)
    db.commit()
    return Response(status_code=status.HTTP_204_NO_CONTENT)


@router.get("/feed", response_model=list[ActivityOut])
def activity_feed(auth: AuthContext = Depends(get_auth), db: Session = Depends(get_db)) -> list[ActivityOut]:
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
            users[event.user_id] = _public_user(db, user)
        result.append(ActivityOut(id=event.id, user=users[event.user_id], kind=event.kind, payload=event.payload, created_at=event.created_at))
    return result
