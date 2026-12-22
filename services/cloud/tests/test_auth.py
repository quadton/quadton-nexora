from sqlalchemy import select

from app.models import User
from conftest import headers, register


def test_register_hashes_password_and_returns_tokens(client, app):
    data = register(client)
    assert data["tokenType"] == "bearer"
    assert data["user"]["email"] == "pilot@example.com"
    assert data["user"]["displayName"] == "Pilot"
    assert data["device"]["platform"] == "linux"
    assert data["accessToken"] and data["refreshToken"]
    with app.state.db.session_factory() as db:
        user = db.scalar(select(User).where(User.email == "pilot@example.com"))
        assert user is not None
        assert user.password_hash != "NexoraPass123"
        assert user.password_hash.startswith("$argon2")
        assert "NexoraPass123" not in user.password_hash


def test_duplicate_email_is_rejected_case_insensitively(client):
    register(client, email="Pilot@Example.com")
    response = client.post(
        "/api/v1/auth/register",
        json={"email": "pilot@example.com", "password": "AnotherPass123", "displayName": "Other", "deviceName": "D", "platform": "windows"},
    )
    assert response.status_code == 409
    assert "already exists" in response.json()["detail"]


def test_weak_or_short_password_is_rejected(client):
    response = client.post(
        "/api/v1/auth/register",
        json={"email": "weak@example.com", "password": "short1", "displayName": "Weak", "deviceName": "D", "platform": "linux"},
    )
    assert response.status_code == 422
    response = client.post(
        "/api/v1/auth/register",
        json={"email": "weak@example.com", "password": "onlyletterslong", "displayName": "Weak", "deviceName": "D", "platform": "linux"},
    )
    assert response.status_code == 422


def test_login_errors_are_generic_and_success_creates_a_device(client):
    register(client)
    wrong_email = client.post(
        "/api/v1/auth/login",
        json={"email": "nobody@example.com", "password": "NexoraPass123", "deviceName": "Second", "platform": "macos"},
    )
    wrong_password = client.post(
        "/api/v1/auth/login",
        json={"email": "pilot@example.com", "password": "WrongPass123", "deviceName": "Second", "platform": "macos"},
    )
    assert wrong_email.status_code == wrong_password.status_code == 401
    assert wrong_email.json()["detail"] == wrong_password.json()["detail"] == "Invalid email or password"

    login = client.post(
        "/api/v1/auth/login",
        json={"email": "PILOT@example.com", "password": "NexoraPass123", "deviceName": "Laptop", "platform": "macos"},
    )
    assert login.status_code == 200
    devices = client.get("/api/v1/devices", headers=headers(login.json()["accessToken"]))
    assert devices.status_code == 200
    assert {d["name"] for d in devices.json()} == {"Test desktop", "Laptop"}


def test_refresh_rotation_and_reuse_protection(client):
    first = register(client)
    refreshed = client.post("/api/v1/auth/refresh", json={"refreshToken": first["refreshToken"]})
    assert refreshed.status_code == 200
    second = refreshed.json()
    assert second["refreshToken"] != first["refreshToken"]
    reused = client.post("/api/v1/auth/refresh", json={"refreshToken": first["refreshToken"]})
    assert reused.status_code == 401
    me = client.get("/api/v1/auth/me", headers=headers(second["accessToken"]))
    assert me.status_code == 200
    assert me.json()["email"] == "pilot@example.com"


def test_logout_revokes_refresh_token_but_not_access_token_immediately(client):
    session = register(client)
    response = client.post("/api/v1/auth/logout", json={"refreshToken": session["refreshToken"]}, headers=headers(session["accessToken"]))
    assert response.status_code == 204
    assert client.post("/api/v1/auth/refresh", json={"refreshToken": session["refreshToken"]}).status_code == 401
    assert client.get("/api/v1/auth/me", headers=headers(session["accessToken"])).status_code == 200


def test_revoking_a_device_invalidates_its_tokens_only(client):
    first = register(client, device_name="Desktop")
    second = client.post(
        "/api/v1/auth/login",
        json={"email": "pilot@example.com", "password": "NexoraPass123", "deviceName": "Laptop", "platform": "macos"},
    ).json()
    device_id = second["device"]["id"]
    response = client.delete(f"/api/v1/devices/{device_id}", headers=headers(first["accessToken"]))
    assert response.status_code == 204
    assert client.get("/api/v1/auth/me", headers=headers(second["accessToken"])).status_code == 401
    assert client.post("/api/v1/auth/refresh", json={"refreshToken": second["refreshToken"]}).status_code == 401
    assert client.get("/api/v1/auth/me", headers=headers(first["accessToken"])).status_code == 200
    # A second revocation is a 404; another user cannot revoke the first user's device.
    assert client.delete(f"/api/v1/devices/{device_id}", headers=headers(first["accessToken"])).status_code == 404


def test_authentication_is_required_for_protected_routes(client):
    assert client.get("/api/v1/auth/me").status_code == 401
    assert client.get("/api/v1/devices").status_code == 401
    valid_item = {
        "entityType": "favorite",
        "entityId": "game-1",
        "operation": "upsert",
        "baseVersion": 0,
        "payload": {"gameId": "game-1", "favorited": True, "updatedAt": "2026-05-01T10:00:00.000Z"},
    }
    assert client.post("/api/v1/sync/push", json={"items": [valid_item]}).status_code == 401
    assert client.get("/api/v1/sync/pull").status_code == 401
    assert client.get("/api/v1/auth/me", headers=headers("not-a-jwt")).status_code == 401


def test_health_checks_database(client):
    response = client.get("/api/v1/health")
    assert response.status_code == 200
    assert response.json()["database"] == "reachable"
    assert response.json()["status"] == "ok"
    assert response.json()["version"] == "1.0.0"
