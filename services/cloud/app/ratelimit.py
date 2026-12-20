"""Database-backed rate limiting.

Counters live in the database (tables ``rate_limit_buckets`` and ``rate_limit_hits``),
not in process memory, so the limits also hold when the API runs as several stateless
serverless processes or workers. Each check uses a short sliding-window log per bucket.

Set ``NEXORA_RATE_LIMIT_ENABLED=false`` (or pass ``rate_limit_enabled=False`` in tests)
to turn limiting off.
"""

from __future__ import annotations

import hashlib
import math
import time
from collections.abc import Callable

from fastapi import Depends, HTTPException, Request, status
from sqlalchemy import delete, func, select
from sqlalchemy.orm import Session

from .config import Settings
from .deps import AuthContext, get_auth, get_db, get_settings
from .models import RateLimitBucket, RateLimitHit

MAX_KEY_LENGTH = 160
STALE_HIT_SECONDS = 24 * 3600


def rate_limit_error(retry_after: int) -> HTTPException:
    seconds = max(1, int(retry_after))
    return HTTPException(
        status_code=status.HTTP_429_TOO_MANY_REQUESTS,
        detail=f"Too many requests. Try again in {seconds} {'second' if seconds == 1 else 'seconds'}.",
        headers={"Retry-After": str(seconds)},
    )


def client_ip(request: Request, settings: Settings) -> str:
    if settings.trust_proxy_headers:
        forwarded = request.headers.get("x-forwarded-for")
        if forwarded:
            first = forwarded.split(",")[0].strip()
            if first:
                return first
    if request.client and request.client.host:
        return request.client.host
    return "unknown"


def email_key(email: str) -> str:
    """Email addresses are hashed so the rate limit table never stores plain addresses."""
    normalized = email.strip().lower()
    return hashlib.sha256(normalized.encode("utf-8")).hexdigest()[:32]


def _insert_bucket_ignore(db: Session, bucket: str) -> None:
    dialect = db.get_bind().dialect.name
    if dialect == "postgresql":
        from sqlalchemy.dialects.postgresql import insert as dialect_insert
    elif dialect == "sqlite":
        from sqlalchemy.dialects.sqlite import insert as dialect_insert
    else:  # pragma: no cover - other dialects fall back to a select
        if db.get(RateLimitBucket, bucket) is None:
            db.add(RateLimitBucket(bucket=bucket))
            db.flush()
        return
    db.execute(dialect_insert(RateLimitBucket).values(bucket=bucket).on_conflict_do_nothing())


def check_rate_limit(
    db: Session,
    *,
    bucket: str,
    limit: int,
    window_seconds: int,
    now: float | None = None,
) -> None:
    """Records one hit for ``bucket`` or raises HTTP 429 with a Retry-After header.

    The bucket row is locked with SELECT ... FOR UPDATE on PostgreSQL, so concurrent
    processes count hits for the same key serially. SQLite serializes writers itself.
    """
    if limit <= 0 or window_seconds <= 0:
        return
    current = time.time() if now is None else now
    key = bucket[:MAX_KEY_LENGTH]
    cutoff = current - window_seconds

    _insert_bucket_ignore(db, key)
    db.execute(select(RateLimitBucket.bucket).where(RateLimitBucket.bucket == key).with_for_update())

    db.execute(delete(RateLimitHit).where(RateLimitHit.bucket == key, RateLimitHit.created_at <= cutoff))
    db.execute(delete(RateLimitHit).where(RateLimitHit.created_at < current - STALE_HIT_SECONDS))

    count = db.scalar(
        select(func.count(RateLimitHit.id)).where(RateLimitHit.bucket == key, RateLimitHit.created_at > cutoff)
    ) or 0
    if count >= limit:
        oldest = db.scalar(
            select(func.min(RateLimitHit.created_at)).where(
                RateLimitHit.bucket == key, RateLimitHit.created_at > cutoff
            )
        )
        retry_after = math.ceil(((oldest or current) + window_seconds) - current)
        # Persist bucket row and cleanup even when the request is refused.
        db.commit()
        raise rate_limit_error(retry_after)

    db.add(RateLimitHit(bucket=key, created_at=current))
    db.commit()


def enforce_ip_limit(
    request: Request,
    db: Session,
    settings: Settings,
    *,
    rule: str,
    limit: int,
    window_seconds: int,
    now: float | None = None,
) -> None:
    if not settings.rate_limit_enabled:
        return
    check_rate_limit(
        db,
        bucket=f"{rule}:ip:{client_ip(request, settings)}",
        limit=limit,
        window_seconds=window_seconds,
        now=now,
    )


def enforce_email_limit(
    db: Session,
    settings: Settings,
    *,
    rule: str,
    email: str,
    limit: int,
    window_seconds: int,
    now: float | None = None,
) -> None:
    if not settings.rate_limit_enabled:
        return
    check_rate_limit(
        db,
        bucket=f"{rule}:email:{email_key(email)}",
        limit=limit,
        window_seconds=window_seconds,
        now=now,
    )


def user_rate_limit(rule: str = "api") -> Callable[..., AuthContext]:
    """Dependency for authenticated routes: limit per user id, generous but bounded."""

    def dependency(
        auth: AuthContext = Depends(get_auth),
        db: Session = Depends(get_db),
        settings: Settings = Depends(get_settings),
    ) -> AuthContext:
        if settings.rate_limit_enabled:
            check_rate_limit(
                db,
                bucket=f"{rule}:user:{auth.user.id}",
                limit=settings.rate_limit_api_requests,
                window_seconds=settings.rate_limit_api_window_seconds,
            )
        return auth

    return dependency


def ip_rate_limit(
    rule: str = "api",
    *,
    limit_setting: str = "rate_limit_api_requests",
    window_setting: str = "rate_limit_api_window_seconds",
) -> Callable[..., None]:
    """Dependency for public routes: limit per client IP."""

    def dependency(
        request: Request,
        db: Session = Depends(get_db),
        settings: Settings = Depends(get_settings),
    ) -> None:
        if settings.rate_limit_enabled:
            check_rate_limit(
                db,
                bucket=f"{rule}:ip:{client_ip(request, settings)}",
                limit=getattr(settings, limit_setting),
                window_seconds=getattr(settings, window_setting),
            )

    return dependency
