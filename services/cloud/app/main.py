import logging

from fastapi import Depends, FastAPI
from fastapi.middleware.cors import CORSMiddleware
from sqlalchemy import text

from . import __version__
from .config import Settings, get_settings
from .database import Database
from .deps import get_db
from .routers import auth, devices, discovery, registry, social, sync

logger = logging.getLogger("nexora.cloud")


def create_app(settings: Settings | None = None) -> FastAPI:
    settings = settings or get_settings()
    settings.validate_production_secret()
    app = FastAPI(
        title="Quadton Nexora Cloud API",
        version=__version__,
        description=(
            "Authentication, devices, incremental synchronization, optional social features, "
            "discovery, and community repository metadata for Quadton Nexora."
        ),
        docs_url="/docs" if settings.environment != "production" else None,
        redoc_url=None,
        openapi_url="/openapi.json" if settings.environment != "production" else None,
    )
    app.state.settings = settings
    app.state.db = Database(settings)

    if settings.cors_origins:
        app.add_middleware(
            CORSMiddleware,
            allow_origins=settings.cors_origins,
            allow_credentials=False,
            allow_methods=["GET", "POST", "PATCH", "DELETE", "OPTIONS"],
            allow_headers=["Authorization", "Content-Type"],
        )

    prefix = settings.api_prefix
    app.include_router(auth.router, prefix=prefix)
    app.include_router(devices.router, prefix=prefix)
    app.include_router(sync.router, prefix=prefix)
    app.include_router(social.router, prefix=prefix)
    app.include_router(discovery.router, prefix=prefix)
    app.include_router(registry.router, prefix=prefix)

    @app.get("/health", tags=["health"])
    def health() -> dict:
        return {"status": "ok", "version": __version__}

    @app.get(f"{prefix}/health", tags=["health"])
    def api_health(db=Depends(get_db)) -> dict:
        db.execute(text("SELECT 1"))
        return {"status": "ok", "version": __version__, "database": "reachable"}

    return app


app = create_app()
