import importlib.util
import json
from pathlib import Path

from alembic import command
from alembic.config import Config
from fastapi import FastAPI
from fastapi.testclient import TestClient

from app.config import get_settings

CLOUD_DIR = Path(__file__).resolve().parents[1]
TEST_SECRET = "test-secret-that-is-longer-than-thirty-two-characters"


def load_root_entry():
    """Imports services/cloud/main.py the way Vercel's FastAPI preset does."""
    spec = importlib.util.spec_from_file_location("nexora_vercel_entry", CLOUD_DIR / "main.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_vercel_config_uses_the_root_fastapi_entrypoint_without_path_rewrites():
    config = json.loads((CLOUD_DIR / "vercel.json").read_text(encoding="utf-8"))
    # The FastAPI preset serves the whole app from main.py and passes the original path.
    # A catch-all rewrite to the entry file path would turn every request path into that file
    # path, so FastAPI would answer 404 for every route.
    assert "rewrites" not in config, "do not rewrite paths to the entry file on the FastAPI preset"
    assert config["functions"]["main.py"]["maxDuration"] > 0
    assert "api/index.py" not in config["functions"]
    assert (CLOUD_DIR / "main.py").is_file()
    assert not (CLOUD_DIR / "api" / "index.py").exists(), "keep one ASGI entry point only"
    assert (CLOUD_DIR / ".python-version").read_text(encoding="utf-8").strip() == "3.12"


def test_vercel_entry_serves_real_routes_on_their_public_paths(monkeypatch, tmp_path):
    db_path = tmp_path / "vercel-entry.sqlite3"
    database_url = f"sqlite:///{db_path}"
    monkeypatch.setenv("NEXORA_ENVIRONMENT", "test")
    monkeypatch.setenv("NEXORA_DATABASE_URL", database_url)
    monkeypatch.setenv("NEXORA_JWT_SECRET", TEST_SECRET)
    cfg = Config(str(CLOUD_DIR / "alembic.ini"))
    cfg.set_main_option("script_location", str(CLOUD_DIR / "alembic"))
    cfg.set_main_option("sqlalchemy.url", database_url)
    command.upgrade(cfg, "head")
    get_settings.cache_clear()
    module = load_root_entry()
    try:
        assert isinstance(module.app, FastAPI)
        assert module.app.state.settings.environment == "test"
        with TestClient(module.app) as client:
            health = client.get("/health")
            assert health.status_code == 200, health.text
            assert health.json()["status"] == "ok"

            api_health = client.get("/api/v1/health")
            assert api_health.status_code == 200, api_health.text
            assert api_health.json()["database"] == "reachable"

            # A real API route answers with its own status, not the router's 404.
            me = client.get("/api/v1/auth/me")
            assert me.status_code == 401, me.text

            # The entry file path itself is not an API route; this is what the old
            # catch-all rewrite made every request look like.
            assert client.get("/api/index").status_code == 404

            # Security headers still apply on the entry point.
            assert health.headers["x-content-type-options"] == "nosniff"
    finally:
        module.app.state.db.dispose()
        get_settings.cache_clear()


def test_root_entry_builds_the_app_at_import_without_running_migrations(monkeypatch, tmp_path):
    # Importing the entry must not connect to the database or create tables; Alembic is CLI-only.
    db_path = tmp_path / "not-migrated.sqlite3"
    database_url = f"sqlite:///{db_path}"
    monkeypatch.setenv("NEXORA_ENVIRONMENT", "test")
    monkeypatch.setenv("NEXORA_DATABASE_URL", database_url)
    monkeypatch.setenv("NEXORA_JWT_SECRET", TEST_SECRET)
    get_settings.cache_clear()
    module = load_root_entry()
    try:
        assert not db_path.exists(), "importing the entry must not connect to or migrate the database"
        assert module.app.state.settings.database_url == database_url
    finally:
        module.app.state.db.dispose()
        get_settings.cache_clear()


def test_app_module_does_not_build_the_app_at_import_time():
    source = (CLOUD_DIR / "app" / "main.py").read_text(encoding="utf-8")
    assert "\napp = create_app()" not in source, "the app must be built by the server entry or factory"
    # Alembic migrations are a CLI step; nothing in the app runs migrations at import time.
    for path in (CLOUD_DIR / "app").rglob("*.py"):
        text = path.read_text(encoding="utf-8")
        assert "command.upgrade" not in text
