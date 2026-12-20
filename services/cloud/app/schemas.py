from datetime import date, datetime
from typing import Any, Literal

from pydantic import BaseModel, ConfigDict, EmailStr, Field, field_validator
from pydantic.alias_generators import to_camel


class CamelModel(BaseModel):
    model_config = ConfigDict(alias_generator=to_camel, populate_by_name=True, from_attributes=True)


# ---------- Authentication ----------


class RegisterRequest(CamelModel):
    email: EmailStr
    password: str = Field(min_length=10, max_length=128)
    display_name: str = Field(min_length=1, max_length=60)
    device_name: str = Field(default="Desktop", min_length=1, max_length=80)
    platform: Literal["windows", "linux", "macos", "unknown"] = "unknown"

    @field_validator("password")
    @classmethod
    def password_needs_letter_and_digit(cls, value: str) -> str:
        if not any(c.isalpha() for c in value) or not any(c.isdigit() for c in value):
            raise ValueError("password must contain at least one letter and one digit")
        return value

    @field_validator("display_name")
    @classmethod
    def display_name_not_blank(cls, value: str) -> str:
        value = value.strip()
        if not value:
            raise ValueError("display name must not be blank")
        return value


class LoginRequest(CamelModel):
    email: EmailStr
    password: str = Field(min_length=1, max_length=128)
    device_name: str = Field(default="Desktop", min_length=1, max_length=80)
    platform: Literal["windows", "linux", "macos", "unknown"] = "unknown"


class RefreshRequest(CamelModel):
    refresh_token: str = Field(min_length=20, max_length=256)


class LogoutRequest(CamelModel):
    refresh_token: str = Field(min_length=20, max_length=256)


class UserOut(CamelModel):
    id: str
    email: EmailStr
    display_name: str
    is_admin: bool = False
    is_verified_publisher: bool = False


class UserPublic(CamelModel):
    id: str
    display_name: str
    is_verified_publisher: bool = False
    avatar_color: str = "#60466F"
    avatar_url: str | None = None


class DeviceOut(CamelModel):
    id: str
    name: str
    platform: str
    created_at: datetime
    last_seen_at: datetime


class AuthResponse(CamelModel):
    access_token: str
    refresh_token: str
    token_type: str = "bearer"
    expires_in: int
    user: UserOut
    device: DeviceOut


# ---------- Profile and social ----------


class ProfileOut(CamelModel):
    user_id: str
    bio: str
    avatar_color: str
    visibility: Literal["private", "friends", "public"]
    share_playtime: bool
    share_achievements: bool
    share_activity: bool
    share_collections: bool
    avatar_url: str | None = None
    banner_url: str | None = None
    avatar_updated_at: datetime | None = None
    banner_updated_at: datetime | None = None
    updated_at: datetime

    @field_validator("avatar_url", "banner_url")
    @classmethod
    def image_urls_are_local_paths(cls, value: str | None) -> str | None:
        if value is not None and not value.startswith("/"):
            raise ValueError("profile image URLs must be local API paths")
        return value


class ProfileUpdate(CamelModel):
    display_name: str | None = Field(default=None, min_length=1, max_length=60)
    bio: str | None = Field(default=None, max_length=280)
    avatar_color: str | None = Field(default=None, pattern=r"^#[0-9A-Fa-f]{6}$")
    visibility: Literal["private", "friends", "public"] | None = None
    share_playtime: bool | None = None
    share_achievements: bool | None = None
    share_activity: bool | None = None
    share_collections: bool | None = None


class FriendRequestCreate(CamelModel):
    addressee_id: str = Field(min_length=1, max_length=36)


class FriendshipOut(CamelModel):
    id: str
    user: UserPublic
    status: Literal["pending", "accepted", "blocked"]
    direction: Literal["outgoing", "incoming"]
    created_at: datetime
    updated_at: datetime


class ActivityOut(CamelModel):
    id: str
    user: UserPublic
    kind: str
    payload: dict[str, Any]
    created_at: datetime


# ---------- Synchronization ----------


class SyncItem(CamelModel):
    entity_type: str = Field(min_length=1, max_length=32)
    entity_id: str = Field(min_length=1, max_length=128)
    operation: Literal["upsert", "delete"] = "upsert"
    base_version: int = Field(default=0, ge=0)
    payload: dict[str, Any]


class SyncPushRequest(CamelModel):
    items: list[SyncItem] = Field(min_length=1, max_length=100)


class SyncRecordSnapshot(CamelModel):
    version: int
    deleted: bool
    payload: dict[str, Any]


class SyncResult(CamelModel):
    entity_type: str
    entity_id: str
    status: Literal["applied", "conflict", "rejected"]
    version: int | None = None
    record: SyncRecordSnapshot | None = None
    error: str | None = None


class SyncPushResponse(CamelModel):
    results: list[SyncResult]


class SyncRecordOut(CamelModel):
    seq: int
    entity_type: str
    entity_id: str
    version: int
    deleted: bool
    payload: dict[str, Any]


class SyncPullResponse(CamelModel):
    records: list[SyncRecordOut]
    next_cursor: int
    has_more: bool


# ---------- Discovery ----------


class CatalogGameIn(CamelModel):
    id: str = Field(min_length=2, max_length=80, pattern=r"^[a-z0-9][a-z0-9-]+$")
    title: str = Field(min_length=1, max_length=160)
    summary: str = Field(default="", max_length=1200)
    developer: str | None = Field(default=None, max_length=120)
    publisher: str | None = Field(default=None, max_length=120)
    genres: list[str] = Field(default_factory=list, max_length=12)
    release_date: date | None = None
    cover_url: str | None = Field(default=None, max_length=500)
    hero_url: str | None = Field(default=None, max_length=500)
    accent_color: str | None = Field(default=None, pattern=r"^#[0-9A-Fa-f]{6}$")
    trending_score: int = Field(default=0, ge=0, le=1_000_000)


class CatalogGameOut(CatalogGameIn):
    created_at: datetime
    updated_at: datetime


# ---------- Community repository ----------


class PackageCreate(CamelModel):
    kind: Literal["theme", "extension"]
    name: str = Field(min_length=2, max_length=80)
    version: str = Field(pattern=r"^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$")
    description: str = Field(default="", max_length=600)
    manifest: dict[str, Any]
    download_url: str | None = Field(default=None, max_length=600)
    sha256: str | None = Field(default=None, pattern=r"^[0-9a-f]{64}$")
    permissions: list[str] = Field(default_factory=list, max_length=16)

    @field_validator("download_url")
    @classmethod
    def download_url_must_be_https(cls, value: str | None) -> str | None:
        if value is not None and not value.startswith("https://"):
            raise ValueError("download_url must use HTTPS")
        return value


class PackageReviewCreate(CamelModel):
    rating: int = Field(ge=1, le=5)
    body: str = Field(default="", max_length=2000)


class PackageReviewOut(CamelModel):
    id: str
    package_id: str
    user: UserPublic
    rating: int
    body: str
    created_at: datetime
    updated_at: datetime


class PackageOut(CamelModel):
    id: str
    kind: Literal["theme", "extension"]
    name: str
    version: str
    author: UserPublic
    description: str
    manifest: dict[str, Any]
    download_url: str | None
    sha256: str | None
    permissions: list[str]
    status: Literal["pending", "published", "rejected"]
    verified_publisher: bool
    rating_average: float | None = None
    rating_count: int = 0
    created_at: datetime
    updated_at: datetime


class PackageModeration(CamelModel):
    status: Literal["published", "rejected"]
    verified_publisher: bool = False


class Message(CamelModel):
    message: str
