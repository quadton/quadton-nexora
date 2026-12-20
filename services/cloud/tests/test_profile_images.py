import base64

from fastapi.testclient import TestClient

from conftest import headers, register

PNG = b"\x89PNG\r\n\x1a\n" + b"\x00" * 120
JPEG = b"\xff\xd8\xff\xe0" + b"\x01" * 140
WEBP = b"RIFF" + (100).to_bytes(4, "little") + b"WEBP" + b"VP8 " + b"\x02" * 100


def data_url(mime: str, data: bytes) -> str:
    return f"data:{mime};base64,{base64.b64encode(data).decode('ascii')}"


def profile_payload(updated_at: str = "2026-05-01T10:00:00.000Z", **overrides) -> dict:
    payload = {
        "displayName": "Pilot",
        "bio": "",
        "avatarColor": "#60466F",
        "profileVisibility": "friends",
        "sharePlaytime": False,
        "shareAchievements": False,
        "shareActivity": False,
        "shareCollections": False,
        "updatedAt": updated_at,
    }
    payload.update(overrides)
    return payload


def push_profile(client, token: str, payload: dict, base_version: int = 0):
    return client.post(
        "/api/v1/sync/push",
        json={
            "items": [{
                "entityType": "profile_settings",
                "entityId": "profile",
                "operation": "upsert",
                "baseVersion": base_version,
                "payload": payload,
            }]
        },
        headers=headers(token),
    )


def test_avatar_and_banner_upload_serve_and_remove(client):
    session = register(client, display_name="Pilot")
    h = headers(session["accessToken"])
    user_id = session["user"]["id"]

    # No picture yet: avatarColor is the fallback and the image endpoint is 404.
    own = client.get(f"/api/v1/users/{user_id}/profile", headers=h).json()
    assert own["profile"]["avatarColor"] == "#60466F"
    assert own["profile"]["avatarUrl"] is None and own["profile"]["bannerUrl"] is None
    assert client.get(f"/api/v1/users/{user_id}/avatar").status_code == 404
    assert client.get(f"/api/v1/users/{user_id}/banner").status_code == 404

    avatar = client.put("/api/v1/me/profile/avatar", content=PNG, headers={**h, "Content-Type": "image/png"})
    assert avatar.status_code == 200, avatar.text
    body = avatar.json()
    assert body["avatarColor"] == "#60466F", "avatar color is kept as the fallback"
    assert body["avatarUrl"].startswith(f"/api/v1/users/{user_id}/avatar?v=")
    assert body["avatarUpdatedAt"] is not None
    assert body["bannerUrl"] is None

    served = client.get(body["avatarUrl"])
    assert served.status_code == 200
    assert served.headers["content-type"] == "image/png"
    assert served.headers["x-content-type-options"] == "nosniff"
    assert served.content == PNG

    banner = client.put("/api/v1/me/profile/banner", content=WEBP, headers={**h, "Content-Type": "image/webp"})
    assert banner.status_code == 200, banner.text
    banner_url = banner.json()["bannerUrl"]
    assert banner_url.startswith(f"/api/v1/users/{user_id}/banner?v=")
    served_banner = client.get(banner_url)
    assert served_banner.status_code == 200 and served_banner.content == WEBP
    assert served_banner.headers["content-type"] == "image/webp"

    # Other signed-in users see the avatar URL on the public user summary (friend lists).
    other = register(client, email="other@example.com")
    profile = client.get(f"/api/v1/users/{user_id}/profile", headers=headers(other["accessToken"])).json()
    assert profile["user"]["avatarUrl"] == body["avatarUrl"]
    assert profile["user"]["avatarColor"] == "#60466F"
    # No email leaks with the profile summary.
    assert "email" not in str(profile)

    removed = client.delete("/api/v1/me/profile/avatar", headers=h)
    assert removed.status_code == 200 and removed.json()["avatarUrl"] is None
    assert client.get(body["avatarUrl"]).status_code == 404
    still_banner = client.get(f"/api/v1/users/{user_id}/profile", headers=h).json()
    assert still_banner["profile"]["bannerUrl"] == banner_url


def test_upload_validation_rejects_type_size_and_corrupt_data(make_app):
    app = make_app(rate_limit_enabled=False, max_avatar_bytes=1024, max_banner_bytes=2048)
    with TestClient(app) as client:
        session = register(client)
        h = headers(session["accessToken"])

        gif = client.put("/api/v1/me/profile/avatar", content=PNG, headers={**h, "Content-Type": "image/gif"})
        assert gif.status_code == 415
        assert gif.json()["detail"] == "Use a PNG, JPEG, or WebP image."

        mismatch = client.put("/api/v1/me/profile/avatar", content=b"GIF89a" + b"\x00" * 40, headers={**h, "Content-Type": "image/png"})
        assert mismatch.status_code == 422
        assert "not a valid PNG, JPEG, or WebP image" in mismatch.json()["detail"]

        too_big = client.put("/api/v1/me/profile/avatar", content=PNG + b"\x00" * 2000, headers={**h, "Content-Type": "image/png"})
        assert too_big.status_code == 413
        assert too_big.json()["detail"] == "Profile picture must be 1 KB or smaller."

        too_big_banner = client.put("/api/v1/me/profile/banner", content=WEBP + b"\x00" * 4000, headers={**h, "Content-Type": "image/webp"})
        assert too_big_banner.status_code == 413
        assert too_big_banner.json()["detail"] == "Banner must be 2 KB or smaller."

        jpeg = client.put("/api/v1/me/profile/avatar", content=JPEG, headers={**h, "Content-Type": "image/jpeg"})
        assert jpeg.status_code == 200
        assert client.get(jpeg.json()["avatarUrl"]).headers["content-type"] == "image/jpeg"


def test_profile_sync_carries_images_and_mirrors_them_to_the_profile(client):
    session = register(client)
    token = session["accessToken"]
    user_id = session["user"]["id"]

    applied = push_profile(client, token, profile_payload(avatarImage=data_url("image/png", PNG), bannerImage=None))
    assert applied.status_code == 200
    assert applied.json()["results"][0]["status"] == "applied"
    h = headers(token)
    own = client.get(f"/api/v1/users/{user_id}/profile", headers=h).json()["profile"]
    assert own["avatarUrl"] is not None and own["bannerUrl"] is None
    assert client.get(own["avatarUrl"]).content == PNG

    # A newer profile sync with the banner adds it and keeps the avatar.
    second = push_profile(
        client,
        token,
        profile_payload("2026-05-01T11:00:00.000Z", avatarImage=data_url("image/png", PNG), bannerImage=data_url("image/webp", WEBP)),
        base_version=1,
    )
    assert second.json()["results"][0]["status"] == "applied"
    own = client.get(f"/api/v1/users/{user_id}/profile", headers=h).json()["profile"]
    assert own["avatarUrl"] is not None and own["bannerUrl"] is not None

    # null removes a picture from another device.
    cleared = push_profile(
        client,
        token,
        profile_payload("2026-05-01T12:00:00.000Z", avatarImage=None, bannerImage=None),
        base_version=2,
    )
    assert cleared.json()["results"][0]["status"] == "applied"
    own = client.get(f"/api/v1/users/{user_id}/profile", headers=h).json()["profile"]
    assert own["avatarUrl"] is None and own["bannerUrl"] is None
    assert own["avatarColor"] == "#60466F"


def test_sync_rejects_invalid_or_unsupported_profile_images(client):
    session = register(client)
    token = session["accessToken"]

    bad_type = push_profile(client, token, profile_payload(avatarImage=data_url("image/gif", PNG)))
    result = bad_type.json()["results"][0]
    assert result["status"] == "rejected"
    assert "avatarImage" in result["error"]

    mismatch = push_profile(client, token, profile_payload(bannerImage=data_url("image/png", WEBP)))
    result = mismatch.json()["results"][0]
    assert result["status"] == "rejected"
    assert "bannerImage" in result["error"]

    oversized = push_profile(client, token, profile_payload(avatarImage=data_url("image/png", PNG + b"\x00" * (600 * 1024))))
    result = oversized.json()["results"][0]
    assert result["status"] == "rejected"
    assert "avatarImage" in result["error"] and "512 KB" in result["error"]
