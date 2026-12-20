from collections.abc import Iterator

from sqlalchemy import create_engine, event
from sqlalchemy.engine import Engine
from sqlalchemy.orm import DeclarativeBase, Session, sessionmaker
from sqlalchemy.pool import NullPool

from .config import Settings


class Base(DeclarativeBase):
    pass


def make_engine(database_url: str) -> Engine:
    """Builds a SQLAlchemy engine that fits both local dev and serverless hosts.

    - SQLite (tests and local dev) keeps a small local connection pool with WAL journaling.
    - PostgreSQL uses ``NullPool``: each request opens its own connection and closes it when the
      session ends, so a serverless invocation never holds a pooled connection open. Point
      ``NEXORA_DATABASE_URL`` at the host's pooled connection string (for example Supabase's
      transaction pooler URL).
    - psycopg's server-side prepared statements are disabled because PgBouncer transaction pooling
      does not support them.
    - ``hide_parameters=True`` keeps SQL parameters out of exception text and logs.
    """
    if database_url.startswith("sqlite"):
        engine = create_engine(
            database_url,
            pool_pre_ping=True,
            connect_args={"check_same_thread": False},
            hide_parameters=True,
            future=True,
        )
        @event.listens_for(engine, "connect")
        def _sqlite_pragmas(dbapi_connection, _record):  # pragma: no cover - driver callback
            cursor = dbapi_connection.cursor()
            cursor.execute("PRAGMA foreign_keys=ON")
            cursor.execute("PRAGMA journal_mode=WAL")
            cursor.close()
        return engine

    connect_args: dict = {}
    if database_url.startswith("postgresql+psycopg"):
        connect_args["prepare_threshold"] = None
    return create_engine(
        database_url,
        poolclass=NullPool,
        pool_pre_ping=True,
        connect_args=connect_args,
        hide_parameters=True,
        future=True,
    )


def make_session_factory(engine: Engine) -> sessionmaker[Session]:
    return sessionmaker(bind=engine, autoflush=False, expire_on_commit=False)


class Database:
    def __init__(self, settings: Settings):
        self.engine = make_engine(settings.database_url)
        self.session_factory = make_session_factory(self.engine)

    def session(self) -> Iterator[Session]:
        db = self.session_factory()
        try:
            yield db
        finally:
            db.close()

    def dispose(self) -> None:
        self.engine.dispose()
