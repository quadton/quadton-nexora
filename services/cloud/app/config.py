from functools import lru_cache
from typing import Literal
from urllib.parse import urlsplit

from pydantic import Field, field_validator
from pydantic_settings import BaseSettings, SettingsConfigDict

# Rejected in production. Kept only so local `.env` files from earlier versions fail loudly.
DEFAULT_JWT_SECRET_PREFIX = "development-only-"
MIN_JWT_SECRET_LENGTH = 32


def normalize_database_url(value: str) -> str:
    """Returns a SQLAlchemy URL using the psycopg driver for Postgres URLs.

    Supabase and other hosts hand out ``postgresql://`` or ``postgres://`` URLs. The value is only
    read from the environment and is never logged or echoed in errors.
    """
    url = value.strip()
    for prefix in ("postgres://", "postgresql://"):
        if url.startswith(prefix):
            return "postgresql+psycopg://" + url[len(prefix):]
    return url


class Settings(BaseSettings):
    """Runtime configuration.

    Every value comes from ``NEXORA_*`` environment variables (or a local ``.env`` file that is
    never committed). ``database_url`` and ``jwt_secret`` have no in-code defaults and are hidden
    from ``repr`` so they cannot leak into logs by accident.
    """

    model_config = SettingsConfigDict(env_prefix="NEXORA_", env_file=".env", extra="ignore")

    environment: Literal["development", "test", "production"] = "development"
    database_url: str = Field(repr=False)
    jwt_secret: str = Field(repr=False)
    access_token_minutes: int = Field(default=15, ge=1, le=120)
    refresh_token_days: int = Field(default=30, ge=1, le=180)
    # Explicit browser-origin allowlist. Wildcards such as "*" are rejected.
    cors_origins: list[str] = Field(default_factory=list)
    api_prefix: str = "/api/v1"
    max_sync_batch: int = Field(default=100, ge=1, le=500)

    # Database-backed rate limits. Disable with NEXORA_RATE_LIMIT_ENABLED=false in tests.
    rate_limit_enabled: bool = True
    rate_limit_login_attempts: int = Field(default=10, ge=1, le=1000)
    rate_limit_login_window_seconds: int = Field(default=15 * 60, ge=1)
    rate_limit_register_attempts: int = Field(default=10, ge=1, le=1000)
    rate_limit_register_window_seconds: int = Field(default=15 * 60, ge=1)
    rate_limit_refresh_attempts: int = Field(default=30, ge=1, le=10000)
    rate_limit_refresh_window_seconds: int = Field(default=60, ge=1)
    rate_limit_api_requests: int = Field(default=120, ge=1, le=100000)
    rate_limit_api_window_seconds: int = Field(default=60, ge=1)
    # Set true only behind a trusted reverse proxy (Vercel, Docker reverse proxy) that overwrites
    # X-Forwarded-For and X-Forwarded-Proto. Used for per-client rate limits and HSTS detection.
    trust_proxy_headers: bool = False

    # Profile picture (256x256) and banner (1024x512) size caps in bytes.
    max_avatar_bytes: int = Field(default=512 * 1024, ge=1024, le=8 * 1024 * 1024)
    max_banner_bytes: int = Field(default=1024 * 1024, ge=1024, le=16 * 1024 * 1024)

    @field_validator("database_url")
    @classmethod
    def database_url_must_not_be_blank(cls, value: str) -> str:
        normalized = normalize_database_url(value)
        if not normalized:
            raise ValueError("NEXORA_DATABASE_URL must not be empty")
        return normalized

    @field_validator("cors_origins")
    @classmethod
    def cors_origins_must_be_explicit(cls, value: list[str]) -> list[str]:
        cleaned: list[str] = []
        for origin in value:
            text = str(origin).strip().rstrip("/")
            if not text or "*" in text:
                raise ValueError(
                    "NEXORA_CORS_ORIGINS must list explicit origins; wildcards such as '*' are not allowed"
                )
            parts = urlsplit(text)
            if (
                parts.scheme not in ("http", "https")
                or not parts.netloc
                or parts.path not in ("", "/")
                or parts.query
                or parts.fragment
            ):
                raise ValueError(
                    "each NEXORA_CORS_ORIGINS entry must be an origin such as https://app.example.com"
                )
            if parts.username or parts.password:
                raise ValueError("NEXORA_CORS_ORIGINS entries must not contain credentials")
            normalized = f"{parts.scheme}://{parts.netloc}"
            if normalized not in cleaned:
                cleaned.append(normalized)
        return cleaned

    @property
    def is_postgres(self) -> bool:
        return self.database_url.startswith("postgresql+psycopg://")

    @property
    def is_sqlite(self) -> bool:
        return self.database_url.startswith("sqlite")

    def validate_startup(self) -> None:
        """Fails loudly on unsafe configuration. Messages never include a secret or database URL."""
        if self.environment == "production":
            if len(self.jwt_secret) < MIN_JWT_SECRET_LENGTH:
                raise RuntimeError("NEXORA_JWT_SECRET must contain at least 32 characters in production")
            if self.jwt_secret.startswith(DEFAULT_JWT_SECRET_PREFIX):
                raise RuntimeError(
                    "NEXORA_JWT_SECRET must be a fresh random value in production, not the development default"
                )
            if not self.is_postgres:
                raise RuntimeError(
                    "production must use PostgreSQL (set NEXORA_DATABASE_URL to a postgresql:// URL)"
                )
        elif not (self.is_postgres or self.is_sqlite):
            raise RuntimeError("NEXORA_DATABASE_URL must be a postgresql:// or sqlite:// URL")


@lru_cache
def get_settings() -> Settings:
    return Settings()
