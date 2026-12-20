import logging
from urllib.parse import urlsplit

from fastapi import Depends, FastAPI, Request
from fastapi.exceptions import RequestValidationError
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import JSONResponse
from sqlalchemy import text

from . import __version__
from .config import Settings, get_settings
from .database import Database
from .deps import get_db
from .logging_utils import SecretRedactingFilter
from .routers import auth, devices, discovery, registry, social, sync

logger = logging.getLogger("nexora.cloud")

HSTS_VALUE = "max-age=31536000; includeSubDomains"


def _configure_log_redaction(settings: Settings) -> None:
    """Installs a filter that hides the JWT secret, the database password, and bearer tokens."""
    secrets = [settings.jwt_secret]
    try:
        password = urlsplit(settings.database_url).password
    except ValueError:
        password = None
    if password:
        secrets.append(password)
    redacting = SecretRedactingFilter(secrets)
    for name in ("", "nexora.cloud", "uvicorn", "uvicorn.error", "uvicorn.access", "sqlalchemy.engine"):
        target = logging.getLogger(name)
        if not any(isinstance(existing, SecretRedactingFilter) for existing in target.filters):
            target.addFilter(redacting)


def _request_is_https(request: Request, settings: Settings) -> bool:
    if request.url.scheme == "https":
        return True
    # Serverless hosts such as Vercel terminate TLS and forward the original scheme.
    if settings.trust_proxy_headers or settings.environment == "production":
        forwarded = request.headers.get("x-forwarded-proto", "")
        return forwarded.split(",")[0].strip().lower() == "https"
    return False


def create_app(settings: Settings | None = None) -> FastAPI:
    settings = settings or get_settings()
    # Raises a RuntimeError with a safe message when production settings are unsafe.
    settings.validate_startup()
    _configure_log_redaction(settings)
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
        # Explicit allowlist from NEXORA_CORS_ORIGINS. Wildcards are rejected by Settings.
        app.add_middleware(
            CORSMiddleware,
            allow_origins=settings.cors_origins,
            allow_credentials=False,
            allow_methods=["GET", "POST", "PATCH", "PUT", "DELETE", "OPTIONS"],
            allow_headers=["Authorization", "Content-Type"],
            expose_headers=["Retry-After"],
            max_age=600,
        )

    @app.middleware("http")
    async def security_headers(request: Request, call_next):
        response = await call_next(request)
        response.headers.setdefault("X-Content-Type-Options", "nosniff")
        response.headers.setdefault("X-Frame-Options", "DENY")
        response.headers.setdefault("Referrer-Policy", "no-referrer")
        if _request_is_https(request, settings):
            response.headers.setdefault("Strict-Transport-Security", HSTS_VALUE)
        return response

    @app.exception_handler(RequestValidationError)
    async def validation_error_handler(_request: Request, exc: RequestValidationError) -> JSONResponse:
        # Never echo request input back. A rejected login or register body may contain a password.
        errors = [
            {
                "loc": list(error.get("loc", ())),
                "msg": error.get("msg", "Invalid value"),
                "type": error.get("type", "value_error"),
            }
            for error in exc.errors()
        ]
        return JSONResponse(status_code=422, content={"detail": errors})

    @app.exception_handler(Exception)
    async def unhandled_error_handler(request: Request, exc: Exception) -> JSONResponse:
        # Log only the type and route. Exception text can contain connection details or secrets.
        logger.error("unhandled error on %s %s (%s)", request.method, request.url.path, type(exc).__name__)
        return JSONResponse(status_code=500, content={"detail": "Internal server error"})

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
