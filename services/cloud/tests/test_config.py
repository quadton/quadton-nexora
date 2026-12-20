import pytest
from pydantic import ValidationError
from sqlalchemy.pool import NullPool

from app.config import Settings, get_settings, normalize_database_url
from app.database import make_engine
from app.main import create_app

LONG_SECRET = "s3cr3t-value-that-is-longer-than-thirty-two-characters"
PG_URL = "postgresql+psycopg://nexora:db-password-placeholder@db.example.com:6543/postgres?sslmode=require"
DEV_SECRET = "development-only-secret-change-before-production-32bytes"


def production_settings(**overrides) -> Settings:
    values = dict(environment="production", database_url=PG_URL, jwt_secret=LONG_SECRET)
    values.update(overrides)
    return Settings(_env_file=None, **values)


def test_production_rejects_short_or_default_jwt_secret_without_echoing_it():
    for secret in (DEV_SECRET, "short-secret", "x" * 31):
        with pytest.raises(RuntimeError) as exc:
            create_app(production_settings(jwt_secret=secret))
        message = str(exc.value)
        assert "NEXORA_JWT_SECRET" in message
        assert secret not in message, "startup errors must never repeat the secret"


def test_production_accepts_a_fresh_32_plus_character_secret():
    application = create_app(production_settings(jwt_secret="z" * 32))
    try:
        assert application.state.settings.environment == "production"
    finally:
        application.state.db.dispose()


def test_production_requires_postgres_and_keeps_the_url_out_of_the_error():
    for url in ("sqlite:///./local.db", "sqlite:///:memory:"):
        with pytest.raises(RuntimeError) as exc:
            create_app(production_settings(database_url=url))
        assert "PostgreSQL" in str(exc.value)
        assert "local.db" not in str(exc.value)


def test_non_postgres_urls_are_rejected_in_development_too():
    settings = Settings(
        _env_file=None,
        environment="development",
        database_url="mysql+pymysql://user:pass@host/db",
        jwt_secret=LONG_SECRET,
    )
    with pytest.raises(RuntimeError, match="postgresql"):
        settings.validate_startup()


def test_database_url_and_secret_are_required_from_the_environment(monkeypatch):
    monkeypatch.delenv("NEXORA_DATABASE_URL", raising=False)
    monkeypatch.delenv("NEXORA_JWT_SECRET", raising=False)
    get_settings.cache_clear()
    with pytest.raises(ValidationError) as exc:
        Settings(_env_file=None)
    text = str(exc.value)
    assert "database_url" in text and "jwt_secret" in text
    assert "Field required" in text
    get_settings.cache_clear()


def test_settings_read_from_env_normalize_postgres_and_hide_values_in_repr(monkeypatch):
    monkeypatch.setenv("NEXORA_ENVIRONMENT", "test")
    monkeypatch.setenv("NEXORA_DATABASE_URL", "postgres://nexora:db-password-placeholder@db.example.com:6543/postgres?sslmode=require")
    monkeypatch.setenv("NEXORA_JWT_SECRET", LONG_SECRET)
    get_settings.cache_clear()
    try:
        settings = get_settings()
        assert settings.database_url.startswith("postgresql+psycopg://")
        assert settings.database_url.endswith("@db.example.com:6543/postgres?sslmode=require")
        assert settings.is_postgres and not settings.is_sqlite
        shown = repr(settings)
        assert LONG_SECRET not in shown
        assert "db-password-placeholder" not in shown
        assert "database_url" not in shown and "jwt_secret" not in shown
    finally:
        get_settings.cache_clear()


def test_normalize_database_url_keeps_sqlite_and_psycopg_urls():
    assert normalize_database_url(" sqlite:///./x.db ") == "sqlite:///./x.db"
    assert normalize_database_url("postgresql+psycopg://u:p@h/db") == "postgresql+psycopg://u:p@h/db"
    assert normalize_database_url("postgresql://u:p@h/db") == "postgresql+psycopg://u:p@h/db"
    assert normalize_database_url("postgres://u:p@h/db") == "postgresql+psycopg://u:p@h/db"


def test_postgres_engine_uses_null_pool_for_serverless_connections():
    engine = make_engine(PG_URL)
    try:
        assert isinstance(engine.pool, NullPool), "no pooled connection may be held between invocations"
        assert engine.dialect.name == "postgresql"
    finally:
        engine.dispose()
