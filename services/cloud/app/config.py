from functools import lru_cache
from typing import Literal

from pydantic import Field, field_validator
from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    """Runtime configuration. Secrets come from environment variables, never from files in Git."""

    model_config = SettingsConfigDict(env_prefix="NEXORA_", env_file=".env", extra="ignore")

    environment: Literal["development", "test", "production"] = "development"
    database_url: str = "sqlite:///./nexora-cloud.db"
    jwt_secret: str = "development-only-secret-change-before-production-32bytes"
    access_token_minutes: int = Field(default=15, ge=1, le=120)
    refresh_token_days: int = Field(default=30, ge=1, le=180)
    cors_origins: list[str] = Field(default_factory=list)
    api_prefix: str = "/api/v1"
    max_sync_batch: int = Field(default=100, ge=1, le=500)

    @field_validator("jwt_secret")
    @classmethod
    def secret_must_be_long(cls, value: str) -> str:
        if len(value) < 32:
            raise ValueError("NEXORA_JWT_SECRET must contain at least 32 characters")
        return value

    @field_validator("database_url")
    @classmethod
    def require_postgres_in_production(cls, value: str, info) -> str:
        env = info.data.get("environment")
        if env == "production" and value.startswith("sqlite"):
            raise ValueError("production must use PostgreSQL (set NEXORA_DATABASE_URL)")
        return value

    def validate_production_secret(self) -> None:
        if self.environment == "production" and self.jwt_secret.startswith("development-only"):
            raise RuntimeError("NEXORA_JWT_SECRET must be replaced in production")


@lru_cache
def get_settings() -> Settings:
    return Settings()
