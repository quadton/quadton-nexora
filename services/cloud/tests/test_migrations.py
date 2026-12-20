from pathlib import Path

from alembic import command
from alembic.config import Config
from sqlalchemy import create_engine, inspect

CLOUD_DIR = Path(__file__).resolve().parents[1]

EXPECTED_TABLES = {
    "users",
    "profiles",
    "devices",
    "auth_sessions",
    "sync_records",
    "friendships",
    "activity_events",
    "catalog_games",
    "community_packages",
    "package_reviews",
    "rate_limit_buckets",
    "rate_limit_hits",
}


def alembic_config(database_url: str, monkeypatch) -> Config:
    monkeypatch.setenv("NEXORA_DATABASE_URL", database_url)
    cfg = Config(str(CLOUD_DIR / "alembic.ini"))
    cfg.set_main_option("script_location", str(CLOUD_DIR / "alembic"))
    cfg.set_main_option("sqlalchemy.url", database_url)
    return cfg


def test_upgrade_downgrade_and_reupgrade_are_clean(tmp_path, monkeypatch):
    database_url = f"sqlite:///{tmp_path / 'migration.sqlite3'}"
    cfg = alembic_config(database_url, monkeypatch)
    command.upgrade(cfg, "head")
    engine = create_engine(database_url)
    inspector = inspect(engine)
    tables = set(inspector.get_table_names())
    assert EXPECTED_TABLES <= tables
    assert "alembic_version" in tables

    unique_names = {c["name"] for c in inspector.get_unique_constraints("sync_records")}
    assert "uq_sync_records_entity" in unique_names
    sync_indexes = {i["name"] for i in inspector.get_indexes("sync_records")}
    assert "ix_sync_records_user_seq" in sync_indexes
    fks = inspector.get_foreign_keys("devices")
    assert fks and fks[0]["referred_table"] == "users"
    profile_columns = {c["name"] for c in inspector.get_columns("profiles")}
    assert {"avatar_data", "avatar_content_type", "avatar_updated_at", "banner_data", "banner_content_type", "banner_updated_at"} <= profile_columns
    assert {"avatar_color", "bio"} <= profile_columns
    engine.dispose()

    command.downgrade(cfg, "base")
    engine = create_engine(database_url)
    remaining = set(inspect(engine).get_table_names())
    assert not (EXPECTED_TABLES & remaining), f"tables left after downgrade: {EXPECTED_TABLES & remaining}"
    engine.dispose()

    command.upgrade(cfg, "head")
    engine = create_engine(database_url)
    assert EXPECTED_TABLES <= set(inspect(engine).get_table_names())
    engine.dispose()


def test_sqlite_foreign_keys_are_enforced_in_migration_tests(app):
    # The application enables PRAGMA foreign_keys; verify the schema declares cascades.
    with app.state.db.engine.connect() as connection:
        inspector = inspect(connection)
        fks = inspector.get_foreign_keys("profiles")
        assert fks[0]["referred_table"] == "users"
        assert fks[0]["options"].get("ondelete") == "CASCADE"
