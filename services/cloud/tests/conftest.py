from __future__ import annotations

from pathlib import Path

import pytest
from alembic import command
from alembic.config import Config
from fastapi.testclient import TestClient

from app.config import Settings
from app.main import create_app

CLOUD_DIR = Path(__file__).resolve().parents[1]
TEST_SECRET = "test-secret-that-is-longer-than-thirty-two-characters"


@pytest.fixture
def app(tmp_path, monkeypatch):
    db_path = tmp_path / "nexora-test.sqlite3"
    database_url = f"sqlite:///{db_path}"
    monkeypatch.setenv("NEXORA_DATABASE_URL", database_url)
    cfg = Config(str(CLOUD_DIR / "alembic.ini"))
    cfg.set_main_option("script_location", str(CLOUD_DIR / "alembic"))
    cfg.set_main_option("sqlalchemy.url", database_url)
    command.upgrade(cfg, "head")

    settings = Settings(
        environment="test",
        database_url=database_url,
        jwt_secret=TEST_SECRET,
        access_token_minutes=15,
        refresh_token_days=30,
        # Rate limiting is covered by its own tests with the limiter enabled.
        rate_limit_enabled=False,
    )
    application = create_app(settings)
    yield application
    application.state.db.dispose()


@pytest.fixture
def make_app(tmp_path, monkeypatch):
    """Builds additional app instances against one migrated database (for multi-process tests)."""
    database_url = f"sqlite:///{tmp_path / 'nexora-rate-limit.sqlite3'}"
    monkeypatch.setenv("NEXORA_DATABASE_URL", database_url)
    cfg = Config(str(CLOUD_DIR / "alembic.ini"))
    cfg.set_main_option("script_location", str(CLOUD_DIR / "alembic"))
    cfg.set_main_option("sqlalchemy.url", database_url)
    command.upgrade(cfg, "head")
    created = []

    def factory(**overrides):
        values = dict(
            environment="test",
            database_url=database_url,
            jwt_secret=TEST_SECRET,
            access_token_minutes=15,
            refresh_token_days=30,
            rate_limit_enabled=True,
        )
        values.update(overrides)
        application = create_app(Settings(**values))
        created.append(application)
        return application

    yield factory
    for application in created:
        application.state.db.dispose()


@pytest.fixture
def client(app):
    with TestClient(app) as test_client:
        yield test_client


def register(
    client: TestClient,
    email: str = "pilot@example.com",
    password: str = "NexoraPass123",
    display_name: str = "Pilot",
    device_name: str = "Test desktop",
    platform: str = "linux",
) -> dict:
    response = client.post(
        "/api/v1/auth/register",
        json={
            "email": email,
            "password": password,
            "displayName": display_name,
            "deviceName": device_name,
            "platform": platform,
        },
    )
    assert response.status_code == 201, response.text
    return response.json()


def headers(token: str) -> dict[str, str]:
    return {"Authorization": f"Bearer {token}"}


def make_admin(app, user_id: str) -> None:
    from app.models import User

    with app.state.db.session_factory() as db:
        user = db.get(User, user_id)
        assert user is not None
        user.is_admin = True
        db.commit()
