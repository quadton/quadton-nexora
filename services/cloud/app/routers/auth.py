from datetime import timedelta

from fastapi import APIRouter, Depends, HTTPException, Response, status
from sqlalchemy import select
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session

from ..config import Settings
from ..deps import AuthContext, as_utc, get_auth, get_db, get_settings
from ..models import AuthSession, Device, Profile, User, utcnow
from ..schemas import AuthResponse, DeviceOut, LoginRequest, LogoutRequest, RefreshRequest, RegisterRequest, UserOut
from ..security import create_access_token, hash_password, hash_refresh_token, new_refresh_token, verify_password

router = APIRouter(prefix="/auth", tags=["authentication"])


def user_out(user: User) -> UserOut:
    return UserOut(
        id=user.id,
        email=user.email,
        display_name=user.display_name,
        is_admin=user.is_admin,
        is_verified_publisher=user.is_verified_publisher,
    )


def _issue_tokens(db: Session, settings: Settings, user: User, device: Device) -> AuthResponse:
    now = utcnow()
    raw_refresh = new_refresh_token()
    session = AuthSession(
        user_id=user.id,
        device_id=device.id,
        refresh_token_hash=hash_refresh_token(raw_refresh),
        expires_at=now + timedelta(days=settings.refresh_token_days),
        created_at=now,
    )
    db.add(session)
    access_token, expires_in = create_access_token(settings, user.id, device.id)
    device.last_seen_at = now
    return AuthResponse(
        access_token=access_token,
        refresh_token=raw_refresh,
        token_type="bearer",
        expires_in=expires_in,
        user=user_out(user),
        device=DeviceOut.model_validate(device),
    )


@router.post("/register", response_model=AuthResponse, status_code=status.HTTP_201_CREATED)
def register(payload: RegisterRequest, db: Session = Depends(get_db), settings: Settings = Depends(get_settings)) -> AuthResponse:
    email = str(payload.email).strip().lower()
    if db.scalar(select(User).where(User.email == email)) is not None:
        raise HTTPException(status_code=status.HTTP_409_CONFLICT, detail="An account with this email already exists")
    now = utcnow()
    user = User(
        email=email,
        password_hash=hash_password(payload.password),
        display_name=payload.display_name.strip(),
        created_at=now,
        updated_at=now,
    )
    db.add(user)
    db.flush()
    db.add(Profile(user_id=user.id, updated_at=now))
    device = Device(user_id=user.id, name=payload.device_name.strip(), platform=payload.platform, created_at=now, last_seen_at=now)
    db.add(device)
    db.flush()
    response = _issue_tokens(db, settings, user, device)
    try:
        db.commit()
    except IntegrityError:
        db.rollback()
        raise HTTPException(status_code=status.HTTP_409_CONFLICT, detail="An account with this email already exists") from None
    return response


@router.post("/login", response_model=AuthResponse)
def login(payload: LoginRequest, db: Session = Depends(get_db), settings: Settings = Depends(get_settings)) -> AuthResponse:
    email = str(payload.email).strip().lower()
    user = db.scalar(select(User).where(User.email == email))
    # Verify against a dummy hash even for unknown emails to keep timing similar.
    password_ok = verify_password(payload.password, user.password_hash if user else hash_password("not-a-real-password-1"))
    if user is None or not password_ok:
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Invalid email or password")
    now = utcnow()
    device = Device(user_id=user.id, name=payload.device_name.strip(), platform=payload.platform, created_at=now, last_seen_at=now)
    db.add(device)
    db.flush()
    response = _issue_tokens(db, settings, user, device)
    db.commit()
    return response


@router.post("/refresh", response_model=AuthResponse)
def refresh(payload: RefreshRequest, db: Session = Depends(get_db), settings: Settings = Depends(get_settings)) -> AuthResponse:
    now = utcnow()
    token_hash = hash_refresh_token(payload.refresh_token)
    session = db.scalar(select(AuthSession).where(AuthSession.refresh_token_hash == token_hash).with_for_update())
    if session is None or session.revoked_at is not None or as_utc(session.expires_at) <= now:
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Refresh token is invalid or expired")
    device = db.get(Device, session.device_id)
    user = db.get(User, session.user_id)
    if device is None or user is None or device.revoked_at is not None:
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Session is no longer active")
    response = _issue_tokens(db, settings, user, device)
    replacement = db.scalar(select(AuthSession).where(AuthSession.refresh_token_hash == hash_refresh_token(response.refresh_token)))
    session.revoked_at = now
    session.replaced_by = replacement.id if replacement else None
    db.commit()
    return response


@router.post("/logout", status_code=status.HTTP_204_NO_CONTENT)
def logout(
    payload: LogoutRequest,
    auth: AuthContext = Depends(get_auth),
    db: Session = Depends(get_db),
) -> Response:
    session = db.scalar(
        select(AuthSession).where(
            AuthSession.refresh_token_hash == hash_refresh_token(payload.refresh_token),
            AuthSession.user_id == auth.user.id,
        )
    )
    if session is not None and session.revoked_at is None:
        session.revoked_at = utcnow()
        db.commit()
    return Response(status_code=status.HTTP_204_NO_CONTENT)


@router.get("/me", response_model=UserOut)
def me(auth: AuthContext = Depends(get_auth)) -> UserOut:
    return user_out(auth.user)
