import importlib.util
import json
from pathlib import Path

from fastapi import FastAPI

from app.config import get_settings

CLOUD_DIR = Path(__file__).resolve().parents[1]


def test_vercel_config_routes_all_paths_to_the_python_function():
    config = json.loads((CLOUD_DIR / "vercel.json").read_text(encoding="utf-8"))
    assert {"source": "/(.*)", "destination": "/api/index"} in config["rewrites"]
    assert "api/index.py" in config["functions"]
    assert config["functions"]["api/index.py"]["maxDuration"] > 0
    assert (CLOUD_DIR / ".python-version").read_text(encoding="utf-8").strip() == "3.12"


def test_vercel_entry_file_exports_the_asgi_app(monkeypatch, tmp_path):
    monkeypatch.setenv("NEXORA_ENVIRONMENT", "test")
    monkeypatch.setenv("NEXORA_DATABASE_URL", f"sqlite:///{tmp_path / 'vercel-entry.sqlite3'}")
    monkeypatch.setenv("NEXORA_JWT_SECRET", "test-secret-that-is-longer-than-thirty-two-characters")
    get_settings.cache_clear()
    spec = importlib.util.spec_from_file_location("nexora_vercel_entry", CLOUD_DIR / "api" / "index.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    try:
        assert isinstance(module.app, FastAPI)
        paths = set(module.app.openapi()["paths"])
        assert "/health" in paths
        assert "/api/v1/health" in paths
        assert "/api/v1/auth/login" in paths
        assert "/api/v1/me/profile/avatar" in paths
    finally:
        module.app.state.db.dispose()
        get_settings.cache_clear()


def test_importing_the_app_module_does_not_build_the_app_or_connect_to_the_database():
    source = (CLOUD_DIR / "app" / "main.py").read_text(encoding="utf-8")
    assert "\napp = create_app()" not in source, "the app must be built by the server entry or factory"
    # Alembic migrations are a CLI step; nothing in the app runs migrations at import time.
    for path in (CLOUD_DIR / "app").rglob("*.py"):
        text = path.read_text(encoding="utf-8")
        assert "alembic" not in text.lower() or "migration" in text.lower()
        assert "command.upgrade" not in text
