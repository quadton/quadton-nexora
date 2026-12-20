import logging

from fastapi.testclient import TestClient
from pydantic import ValidationError
import pytest

from app.config import Settings
from app.logging_utils import SecretRedactingFilter, redact_text
from conftest import TEST_SECRET

SQLITE_URL = "sqlite:///./security-test.db"


def settings_with(**overrides) -> Settings:
    values = dict(environment="test", database_url=SQLITE_URL, jwt_secret=TEST_SECRET)
    values.update(overrides)
    return Settings(_env_file=None, **values)


def test_cors_uses_the_explicit_allowlist(make_app):
    app = make_app(rate_limit_enabled=False, cors_origins=["https://app.nexora.example"])
    with TestClient(app) as client:
        allowed = client.options(
            "/api/v1/auth/login",
            headers={
                "Origin": "https://app.nexora.example",
                "Access-Control-Request-Method": "POST",
                "Access-Control-Request-Headers": "authorization,content-type",
            },
        )
        assert allowed.status_code == 200
        assert allowed.headers["access-control-allow-origin"] == "https://app.nexora.example"

        simple = client.get("/health", headers={"Origin": "https://app.nexora.example"})
        assert simple.headers["access-control-allow-origin"] == "https://app.nexora.example"

        denied = client.get("/health", headers={"Origin": "https://evil.example"})
        assert "access-control-allow-origin" not in denied.headers

        denied_preflight = client.options(
            "/api/v1/auth/login",
            headers={"Origin": "https://evil.example", "Access-Control-Request-Method": "POST"},
        )
        assert "access-control-allow-origin" not in denied_preflight.headers


def test_cors_is_off_when_no_origins_are_configured(app):
    with TestClient(app) as client:
        response = client.get("/health", headers={"Origin": "https://app.nexora.example"})
    assert "access-control-allow-origin" not in response.headers


def test_cors_rejects_wildcards_and_non_origin_entries():
    for origins in (["*"], ["https://*.example.com"], ["https://app.example.com/path"], ["app.example.com"], [""]):
        with pytest.raises(ValidationError):
            settings_with(cors_origins=origins)


def test_cors_origins_are_trimmed_and_deduplicated():
    settings = settings_with(
        cors_origins=["https://App.Example.com/", "https://App.Example.com", "http://localhost:5173"]
    )
    # Host casing is preserved; trailing slash is removed and duplicates collapse.
    assert settings.cors_origins == ["https://App.Example.com", "http://localhost:5173"]


def test_security_headers_are_set_on_responses(app):
    with TestClient(app) as client:
        response = client.get("/health")
    assert response.status_code == 200
    assert response.headers["x-content-type-options"] == "nosniff"
    assert response.headers["x-frame-options"] == "DENY"
    assert response.headers["referrer-policy"] == "no-referrer"
    assert "strict-transport-security" not in response.headers, "plain HTTP responses must not send HSTS"


def test_hsts_is_sent_only_for_https_requests(make_app):
    direct = make_app(rate_limit_enabled=False)
    with TestClient(direct, base_url="https://testserver") as client:
        response = client.get("/health")
    assert response.headers["strict-transport-security"] == "max-age=31536000; includeSubDomains"

    proxied = make_app(rate_limit_enabled=False, trust_proxy_headers=True)
    with TestClient(proxied) as client:
        https = client.get("/health", headers={"X-Forwarded-Proto": "https"})
        assert https.headers["strict-transport-security"] == "max-age=31536000; includeSubDomains"
        plain = client.get("/health", headers={"X-Forwarded-Proto": "http"})
        assert "strict-transport-security" not in plain.headers

    untrusted = make_app(rate_limit_enabled=False, trust_proxy_headers=False)
    with TestClient(untrusted) as client:
        ignored = client.get("/health", headers={"X-Forwarded-Proto": "https"})
        assert "strict-transport-security" not in ignored.headers


def test_validation_errors_do_not_echo_request_secrets(client):
    response = client.post(
        "/api/v1/auth/register",
        json={
            "email": "not-an-email",
            "password": "SuperSecretPass123",
            "displayName": "Pilot",
            "deviceName": "Desktop",
            "platform": "linux",
        },
    )
    assert response.status_code == 422
    body = response.text
    assert "SuperSecretPass123" not in body
    assert "not-an-email" not in body
    assert '"input"' not in body
    detail = response.json()["detail"]
    assert detail and {"loc", "msg", "type"} <= set(detail[0])


def test_unhandled_errors_return_a_generic_message(app):
    @app.get("/boom")
    def boom():
        raise RuntimeError("cannot reach postgresql://user:top-secret@db.example/app")

    with TestClient(app, raise_server_exceptions=False) as client:
        response = client.get("/boom")
    assert response.status_code == 500
    assert response.json() == {"detail": "Internal server error"}
    assert "top-secret" not in response.text
    assert "postgresql" not in response.text


def test_redaction_masks_passwords_tokens_and_known_secrets():
    secret = "known-jwt-secret-value-for-the-redaction-test"
    raw = (
        "connect postgresql://nexora:top-secret@db.example:6543/postgres failed; "
        "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig; secret=" + secret
    )
    cleaned = redact_text(raw, [secret])
    assert "top-secret" not in cleaned
    assert "nexora:[redacted]@db.example" in cleaned
    assert "Bearer [redacted]" in cleaned
    assert secret not in cleaned


def test_logging_filter_redacts_messages_and_exception_text():
    secret = "known-jwt-secret-value-for-the-filter-test"
    record = logging.LogRecord(
        "nexora.cloud",
        logging.ERROR,
        __file__,
        1,
        "failed with %s",
        ("postgresql://nexora:top-secret@db.example/app",),
        None,
    )
    assert SecretRedactingFilter([secret]).filter(record)
    assert "top-secret" not in record.getMessage()
    assert "[redacted]" in record.getMessage()
