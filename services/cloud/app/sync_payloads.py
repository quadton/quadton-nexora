from typing import Any, Literal

from pydantic import BaseModel, ConfigDict, Field
from pydantic.alias_generators import to_camel

# Only device-independent entities are accepted. Installations, executable paths, launch profiles,
# local sessions, and tokens are deliberately absent from this allowlist.
ALLOWED_ENTITY_TYPES = {"library_game", "backlog", "favorite", "collection", "profile_settings"}


class _Payload(BaseModel):
    model_config = ConfigDict(alias_generator=to_camel, populate_by_name=True, extra="forbid")


class GameData(_Payload):
    id: str = Field(min_length=1, max_length=128)
    canonical_title: str = Field(min_length=1, max_length=200)
    description: str | None = Field(default=None, max_length=5000)
    developer: str | None = Field(default=None, max_length=200)
    publisher: str | None = Field(default=None, max_length=200)
    release_date: str | None = Field(default=None, max_length=32)
    genres: list[str] = Field(default_factory=list, max_length=12)
    cover_url: str | None = Field(default=None, max_length=600)
    hero_url: str | None = Field(default=None, max_length=600)
    accent_color: str | None = Field(default=None, max_length=9)


class IdentityData(_Payload):
    id: str | None = Field(default=None, max_length=128)
    platform: Literal["steam", "epic", "gog", "xbox", "ubisoft", "ea", "battlenet", "manual"]
    platform_game_id: str = Field(min_length=1, max_length=128)
    title: str = Field(min_length=1, max_length=200)
    ownership_verified: bool = False
    verification_method: str | None = Field(default=None, max_length=80)


class LibraryGamePayload(_Payload):
    game: GameData
    identities: list[IdentityData] = Field(default_factory=list, max_length=32)
    updated_at: str = Field(min_length=10, max_length=40)
    deleted: bool = False


class BacklogPayload(_Payload):
    game_id: str = Field(min_length=1, max_length=128)
    status: Literal["want_to_play", "playing", "paused", "completed", "abandoned", "hundred_percent"]
    progress_percent: int = Field(default=0, ge=0, le=100)
    notes: str | None = Field(default=None, max_length=5000)
    started_at: str | None = Field(default=None, max_length=40)
    completed_at: str | None = Field(default=None, max_length=40)
    updated_at: str = Field(min_length=10, max_length=40)
    deleted: bool = False


class FavoritePayload(_Payload):
    game_id: str = Field(min_length=1, max_length=128)
    favorited: bool
    updated_at: str = Field(min_length=10, max_length=40)


class CollectionPayload(_Payload):
    id: str | None = Field(default=None, max_length=128)
    name: str = Field(min_length=1, max_length=80)
    description: str | None = Field(default=None, max_length=500)
    color: str | None = Field(default=None, max_length=32)
    game_ids: list[str] = Field(default_factory=list, max_length=2000)
    created_at: str | None = Field(default=None, max_length=40)
    updated_at: str = Field(min_length=10, max_length=40)
    deleted: bool = False


class ProfileSettingsPayload(_Payload):
    display_name: str | None = Field(default=None, min_length=1, max_length=60)
    bio: str | None = Field(default=None, max_length=280)
    avatar_color: str | None = Field(default=None, pattern=r"^#[0-9A-Fa-f]{6}$")
    # Base64 data URLs. ``null`` removes the picture; omitting the key keeps the current one.
    avatar_image: str | None = Field(default=None, max_length=3_000_000)
    banner_image: str | None = Field(default=None, max_length=6_000_000)
    profile_visibility: Literal["private", "friends", "public"] | None = None
    share_playtime: bool | None = None
    share_achievements: bool | None = None
    share_activity: bool | None = None
    share_collections: bool | None = None
    updated_at: str = Field(min_length=10, max_length=40)


_MODELS = {
    "library_game": LibraryGamePayload,
    "backlog": BacklogPayload,
    "favorite": FavoritePayload,
    "collection": CollectionPayload,
    "profile_settings": ProfileSettingsPayload,
}


def validate_sync_payload(
    entity_type: str,
    entity_id: str,
    payload: dict[str, Any],
    image_limits: dict[str, int] | None = None,
) -> dict[str, Any]:
    """Validates a sync payload against the allowlisted contract. Raises ValueError when invalid."""
    if entity_type not in _MODELS:
        raise ValueError(f"entity type '{entity_type}' is not synchronizable")
    if payload.get("deleted") is True:
        updated_at = payload.get("updatedAt")
        if not isinstance(updated_at, str) or len(updated_at) < 10:
            raise ValueError("deleted records require updatedAt")
        return payload
    model = _MODELS[entity_type].model_validate(payload)
    dumped = model.model_dump(by_alias=True, mode="json")
    if entity_type == "profile_settings":
        from .profile_images import ProfileImageError, decode_data_url

        limits = image_limits or {"avatar": 512 * 1024, "banner": 1024 * 1024}
        for kind, field in (("avatar", "avatarImage"), ("banner", "bannerImage")):
            value = dumped.get(field)
            if isinstance(value, str):
                try:
                    decode_data_url(value, kind=kind, max_bytes=limits[kind])
                except ProfileImageError as exc:
                    raise ValueError(f"{field}: {exc}") from None
    # An item cannot write a record under a different identity than its envelope.
    if entity_type == "library_game" and dumped["game"]["id"] != entity_id:
        raise ValueError("game.id must match entityId")
    if entity_type == "backlog" and dumped["gameId"] != entity_id:
        raise ValueError("gameId must match entityId")
    if entity_type == "favorite" and dumped["gameId"] != entity_id:
        raise ValueError("gameId must match entityId")
    if entity_type == "collection" and dumped.get("id") not in (None, entity_id):
        raise ValueError("collection id must match entityId")
    return dumped
