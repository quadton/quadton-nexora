from fastapi.testclient import TestClient
from sqlalchemy import func, select

from app.models import RateLimitHit
from app.ratelimit import check_rate_limit
from conftest import headers, register


def login_payload(email: str = "pilot@example.com", password: str = "WrongPass123") -> dict:
    return {"email": email, "password": password, "deviceName": "Desktop", "platform": "linux"}


def test_login_is_limited_per_ip_with_429_and_retry_after(make_app):
    app = make_app(rate_limit_login_attempts=3, rate_limit_register_attempts=100)
    with TestClient(app) as client:
        register(client)
        for _ in range(3):
            assert client.post("/api/v1/auth/login", json=login_payload()).status_code == 401
        blocked = client.post("/api/v1/auth/login", json=login_payload())
        assert blocked.status_code == 429
        assert int(blocked.headers["Retry-After"]) > 0
        assert "Too many requests" in blocked.json()["detail"]
        assert "Try again in" in blocked.json()["detail"]
        # Even the correct password is refused while the bucket is full.
        assert client.post("/api/v1/auth/login", json=login_payload(password="NexoraPass123")).status_code == 429
    with app.state.db.session_factory() as db:
        hits = db.scalar(select(func.count(RateLimitHit.id)).where(RateLimitHit.bucket.like("login:ip:%")))
        assert hits == 3, "counters live in the database table, not in process memory"


def test_login_is_limited_per_email_across_ips(make_app):
    app = make_app(rate_limit_login_attempts=2, rate_limit_register_attempts=100, trust_proxy_headers=True)
    with TestClient(app) as client:
        register(client, email="alice@example.com")
        ip_a = {"X-Forwarded-For": "203.0.113.10"}
        ip_b = {"X-Forwarded-For": "203.0.113.20"}
        # One wrong password against alice from IP A fills one slot.
        assert client.post("/api/v1/auth/login", json=login_payload("alice@example.com"), headers=ip_a).status_code == 401
        # A second slot is consumed from IP B, so the email bucket is full.
        assert client.post("/api/v1/auth/login", json=login_payload("alice@example.com"), headers=ip_b).status_code == 401
        # IP B still has room for another email, but alice is now blocked from every IP.
        assert client.post("/api/v1/auth/login", json=login_payload("bob@example.com"), headers=ip_b).status_code == 401
        blocked = client.post("/api/v1/auth/login", json=login_payload("alice@example.com"), headers={"X-Forwarded-For": "203.0.113.30"})
        assert blocked.status_code == 429
        assert int(blocked.headers["Retry-After"]) > 0
    with app.state.db.session_factory() as db:
        buckets = set(db.scalars(select(RateLimitHit.bucket)).all())
        assert any(bucket.startswith("login:email:") for bucket in buckets)
        assert not any("alice@example.com" in bucket for bucket in buckets), "email addresses are hashed in bucket keys"


def test_register_is_limited_per_ip_and_per_email(make_app):
    app = make_app(rate_limit_register_attempts=2, trust_proxy_headers=True)
    with TestClient(app) as client:
        ok = {"email": "one@example.com", "password": "NexoraPass123", "displayName": "One", "deviceName": "D", "platform": "linux"}
        assert client.post("/api/v1/auth/register", json=ok).status_code == 201
        # Same IP, different email: second attempt allowed, third refused.
        second = {**ok, "email": "two@example.com"}
        assert client.post("/api/v1/auth/register", json=second).status_code == 201
        third = {**ok, "email": "three@example.com"}
        blocked = client.post("/api/v1/auth/register", json=third)
        assert blocked.status_code == 429
        assert int(blocked.headers["Retry-After"]) > 0
        # Another IP can still register, but the same email bucket is separate.
        other_ip = client.post("/api/v1/auth/register", json={**ok, "email": "four@example.com"}, headers={"X-Forwarded-For": "198.51.100.7"})
        assert other_ip.status_code == 201


def test_register_per_email_limit_applies_from_any_ip(make_app):
    app = make_app(rate_limit_register_attempts=2, trust_proxy_headers=True)
    with TestClient(app) as client:
        payload = {"email": "spam@example.com", "password": "NexoraPass123", "displayName": "S", "deviceName": "D", "platform": "linux"}
        assert client.post("/api/v1/auth/register", json=payload).status_code == 201
        # Duplicate email attempt counts against the email bucket too.
        assert client.post("/api/v1/auth/register", json=payload).status_code == 409
        blocked = client.post("/api/v1/auth/register", json=payload, headers={"X-Forwarded-For": "198.51.100.9"})
        assert blocked.status_code == 429
        assert "Too many requests" in blocked.json()["detail"]


def test_refresh_is_limited_per_ip(make_app):
    app = make_app(rate_limit_refresh_attempts=2, rate_limit_register_attempts=100)
    with TestClient(app) as client:
        register(client)
        bogus = {"refreshToken": "x" * 40}
        assert client.post("/api/v1/auth/refresh", json=bogus).status_code == 401
        assert client.post("/api/v1/auth/refresh", json=bogus).status_code == 401
        blocked = client.post("/api/v1/auth/refresh", json=bogus)
        assert blocked.status_code == 429
        assert int(blocked.headers["Retry-After"]) > 0


def test_authenticated_endpoints_are_limited_per_user(make_app):
    app = make_app(rate_limit_api_requests=3, rate_limit_register_attempts=100)
    with TestClient(app) as client:
        alice = register(client, email="alice@example.com")
        bob = register(client, email="bob@example.com")
        a_headers = headers(alice["accessToken"])
        b_headers = headers(bob["accessToken"])
        assert client.get("/api/v1/sync/pull", headers=a_headers).status_code == 200
        assert client.get("/api/v1/friends", headers=a_headers).status_code == 200
        assert client.get("/api/v1/auth/me", headers=a_headers).status_code == 200
        blocked = client.get("/api/v1/sync/pull", headers=a_headers)
        assert blocked.status_code == 429
        assert int(blocked.headers["Retry-After"]) > 0
        assert client.get("/api/v1/friends", headers=a_headers).status_code == 429
        # The limit is per user, so another signed-in user is unaffected.
        assert client.get("/api/v1/sync/pull", headers=b_headers).status_code == 200


def test_public_discovery_is_limited_per_ip(make_app):
    app = make_app(rate_limit_api_requests=3, trust_proxy_headers=True)
    with TestClient(app) as client:
        for _ in range(3):
            assert client.get("/api/v1/discovery/games").status_code == 200
        blocked = client.get("/api/v1/discovery/games")
        assert blocked.status_code == 429
        assert int(blocked.headers["Retry-After"]) > 0
        other_ip = client.get("/api/v1/discovery/games", headers={"X-Forwarded-For": "198.51.100.50"})
        assert other_ip.status_code == 200


def test_limiter_can_be_disabled_via_settings(make_app):
    app = make_app(rate_limit_enabled=False, rate_limit_login_attempts=1, rate_limit_register_attempts=1)
    with TestClient(app) as client:
        register(client, email="one@example.com")
        for _ in range(5):
            assert client.post("/api/v1/auth/login", json=login_payload("one@example.com")).status_code == 401
        assert client.post("/api/v1/auth/register", json={
            "email": "two@example.com", "password": "NexoraPass123", "displayName": "Two", "deviceName": "D", "platform": "linux"
        }).status_code == 201
    with app.state.db.session_factory() as db:
        assert db.scalar(select(func.count(RateLimitHit.id))) == 0


def test_two_app_processes_share_the_same_counters(make_app):
    first_app = make_app(rate_limit_login_attempts=2, rate_limit_register_attempts=100)
    second_app = make_app(rate_limit_login_attempts=2, rate_limit_register_attempts=100)
    with TestClient(first_app) as client:
        register(client)
        assert client.post("/api/v1/auth/login", json=login_payload()).status_code == 401
        assert client.post("/api/v1/auth/login", json=login_payload()).status_code == 401
        assert client.post("/api/v1/auth/login", json=login_payload()).status_code == 429
    # A second stateless server process sees the hits written by the first one.
    with TestClient(second_app) as other_client:
        blocked = other_client.post("/api/v1/auth/login", json=login_payload())
        assert blocked.status_code == 429
        assert int(blocked.headers["Retry-After"]) > 0


def test_window_expiry_and_retry_after_math(app):
    with app.state.db.session_factory() as db:
        check_rate_limit(db, bucket="test:window", limit=2, window_seconds=60, now=1000.0)
        check_rate_limit(db, bucket="test:window", limit=2, window_seconds=60, now=1010.0)
        try:
            check_rate_limit(db, bucket="test:window", limit=2, window_seconds=60, now=1020.0)
            raise AssertionError("third hit inside the window must be refused")
        except Exception as exc:  # HTTPException
            assert getattr(exc, "status_code", None) == 429
            assert exc.headers["Retry-After"] == "40"
            assert exc.detail == "Too many requests. Try again in 40 seconds."
        # Once the oldest hit leaves the sliding window, one new hit is allowed again.
        check_rate_limit(db, bucket="test:window", limit=2, window_seconds=60, now=1061.0)
