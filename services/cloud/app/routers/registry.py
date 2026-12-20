import json
from typing import Literal

from fastapi import APIRouter, Depends, HTTPException, Query, status
from sqlalchemy import func, select
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session

from ..deps import AuthContext, get_db, get_optional_auth, require_admin
from ..models import CommunityPackage, PackageReview, Profile, User, utcnow
from ..ratelimit import ip_rate_limit, user_rate_limit
from ..schemas import PackageCreate, PackageModeration, PackageOut, PackageReviewCreate, PackageReviewOut, UserPublic
from ..extensions_catalog import EXTENSION_CAPABILITIES

router = APIRouter(tags=["community repository"])
require_api_limit = user_rate_limit("api")
public_ip_limit = ip_rate_limit("api")

MAX_MANIFEST_BYTES = 64 * 1024


def _public_user(db: Session, user: User) -> UserPublic:
    profile = db.get(Profile, user.id)
    return UserPublic(
        id=user.id,
        display_name=user.display_name,
        is_verified_publisher=user.is_verified_publisher,
        avatar_color=profile.avatar_color if profile else "#60466F",
    )


def _ratings(db: Session, package_id: str) -> tuple[float | None, int]:
    average, count = db.execute(
        select(func.avg(PackageReview.rating), func.count(PackageReview.id)).where(PackageReview.package_id == package_id)
    ).one()
    return (round(float(average), 2) if average is not None else None, int(count))


def _package_out(db: Session, package: CommunityPackage) -> PackageOut:
    author = db.get(User, package.author_id)
    if author is None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Package author not found")
    average, count = _ratings(db, package.id)
    return PackageOut(
        id=package.id,
        kind=package.kind,
        name=package.name,
        version=package.version,
        author=_public_user(db, author),
        description=package.description,
        manifest=package.manifest,
        download_url=package.download_url,
        sha256=package.sha256,
        permissions=list(package.permissions or []),
        status=package.status,
        verified_publisher=package.verified_publisher,
        rating_average=average,
        rating_count=count,
        created_at=package.created_at,
        updated_at=package.updated_at,
    )


@router.post("/registry/packages", response_model=PackageOut, status_code=status.HTTP_201_CREATED)
def submit_package(payload: PackageCreate, auth: AuthContext = Depends(require_api_limit), db: Session = Depends(get_db)) -> PackageOut:
    encoded = json.dumps(payload.manifest, separators=(",", ":"))
    if len(encoded.encode("utf-8")) > MAX_MANIFEST_BYTES:
        raise HTTPException(status_code=status.HTTP_413_REQUEST_ENTITY_TOO_LARGE, detail="Manifest exceeds 64 KiB")
    if payload.kind == "theme" and payload.permissions:
        raise HTTPException(status_code=status.HTTP_422_UNPROCESSABLE_ENTITY, detail="Themes do not use runtime permissions")
    if payload.kind == "extension":
        unknown = sorted(set(payload.permissions) - EXTENSION_CAPABILITIES)
        if unknown:
            raise HTTPException(
                status_code=status.HTTP_422_UNPROCESSABLE_ENTITY,
                detail=f"Unknown extension permissions: {', '.join(unknown)}",
            )
    if payload.manifest.get("id") and not isinstance(payload.manifest.get("id"), str):
        raise HTTPException(status_code=status.HTTP_422_UNPROCESSABLE_ENTITY, detail="Manifest id must be a string")
    now = utcnow()
    package = CommunityPackage(
        kind=payload.kind,
        name=payload.name.strip(),
        version=payload.version,
        author_id=auth.user.id,
        description=payload.description,
        manifest=payload.manifest,
        download_url=payload.download_url,
        sha256=payload.sha256,
        permissions=payload.permissions,
        status="pending",
        verified_publisher=False,
        created_at=now,
        updated_at=now,
    )
    db.add(package)
    try:
        db.commit()
    except IntegrityError:
        db.rollback()
        raise HTTPException(status_code=status.HTTP_409_CONFLICT, detail="This version is already published by you") from None
    return _package_out(db, package)


@router.get("/registry/packages", response_model=list[PackageOut])
def list_packages(
    kind: Literal["theme", "extension"] | None = None,
    mine: bool = False,
    q: str = Query(default="", max_length=80),
    limit: int = Query(default=50, ge=1, le=100),
    db: Session = Depends(get_db),
    auth: AuthContext | None = Depends(get_optional_auth),
    _limit: None = Depends(public_ip_limit),
) -> list[PackageOut]:
    stmt = select(CommunityPackage)
    if mine:
        if auth is None:
            raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Sign in to list your submissions")
        stmt = stmt.where(CommunityPackage.author_id == auth.user.id)
    else:
        stmt = stmt.where(CommunityPackage.status == "published")
    if kind is not None:
        stmt = stmt.where(CommunityPackage.kind == kind)
    if q.strip():
        pattern = f"%{q.strip().lower()}%"
        stmt = stmt.where(func.lower(CommunityPackage.name).like(pattern))
    rows = db.scalars(stmt.order_by(CommunityPackage.updated_at.desc()).limit(limit)).all()
    return [_package_out(db, row) for row in rows]


@router.get("/registry/packages/{package_id}", response_model=PackageOut)
def get_package(package_id: str, auth: AuthContext = Depends(require_api_limit), db: Session = Depends(get_db)) -> PackageOut:
    package = db.get(CommunityPackage, package_id)
    if package is None or (package.status != "published" and package.author_id != auth.user.id and not auth.user.is_admin):
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Package not found")
    return _package_out(db, package)


@router.post("/registry/packages/{package_id}/reviews", response_model=PackageReviewOut)
def review_package(
    package_id: str,
    payload: PackageReviewCreate,
    auth: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
) -> PackageReviewOut:
    package = db.get(CommunityPackage, package_id)
    if package is None or package.status != "published":
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Published package not found")
    now = utcnow()
    review = db.scalar(select(PackageReview).where(PackageReview.package_id == package_id, PackageReview.user_id == auth.user.id))
    if review is None:
        review = PackageReview(package_id=package_id, user_id=auth.user.id, created_at=now, updated_at=now)
        db.add(review)
    review.rating = payload.rating
    review.body = payload.body.strip()
    review.updated_at = now
    db.commit()
    return PackageReviewOut(
        id=review.id,
        package_id=review.package_id,
        user=_public_user(db, auth.user),
        rating=review.rating,
        body=review.body,
        created_at=review.created_at,
        updated_at=review.updated_at,
    )


@router.get("/registry/packages/{package_id}/reviews", response_model=list[PackageReviewOut])
def list_reviews(
    package_id: str,
    db: Session = Depends(get_db),
    _limit: None = Depends(public_ip_limit),
) -> list[PackageReviewOut]:
    package = db.get(CommunityPackage, package_id)
    if package is None or package.status != "published":
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Published package not found")
    rows = db.scalars(
        select(PackageReview).where(PackageReview.package_id == package_id).order_by(PackageReview.updated_at.desc()).limit(100)
    ).all()
    result = []
    for row in rows:
        user = db.get(User, row.user_id)
        if user is None:
            continue
        result.append(
            PackageReviewOut(
                id=row.id,
                package_id=row.package_id,
                user=_public_user(db, user),
                rating=row.rating,
                body=row.body,
                created_at=row.created_at,
                updated_at=row.updated_at,
            )
        )
    return result


@router.post("/admin/packages/{package_id}/moderation", response_model=PackageOut)
def moderate_package(
    package_id: str,
    payload: PackageModeration,
    _admin: AuthContext = Depends(require_admin),
    _limit: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
) -> PackageOut:
    package = db.get(CommunityPackage, package_id)
    if package is None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Package not found")
    package.status = payload.status
    # Only a human moderator can grant this badge, and only to a published package.
    package.verified_publisher = bool(payload.verified_publisher) if payload.status == "published" else False
    package.updated_at = utcnow()
    db.commit()
    return _package_out(db, package)
