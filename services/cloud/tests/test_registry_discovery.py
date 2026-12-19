from conftest import headers, make_admin, register


def create_catalog_game(client, admin_token: str, game_id: str, **overrides):
    payload = {
        "id": game_id,
        "title": overrides.pop("title", game_id.replace("-", " ").title()),
        "summary": "An original catalog entry.",
        "developer": "Studio",
        "publisher": "Publisher",
        "genres": overrides.pop("genres", ["Adventure"]),
        "releaseDate": overrides.pop("releaseDate", None),
        "trendingScore": overrides.pop("trendingScore", 10),
        **overrides,
    }
    return client.post("/api/v1/admin/catalog", json=payload, headers=headers(admin_token))


def test_admin_catalog_crud_discovery_sections_and_recommendations(client, app):
    admin = register(client, email="admin@example.com")
    user = register(client, email="player@example.com")
    make_admin(app, admin["user"]["id"])
    admin_token, user_token = admin["accessToken"], user["accessToken"]

    denied = create_catalog_game(client, user_token, "denied")
    assert denied.status_code == 403
    assert create_catalog_game(client, admin_token, "nebula-run", genres=["Racing", "Arcade"], releaseDate="2026-01-10", trendingScore=90).status_code == 201
    assert create_catalog_game(client, admin_token, "future-echo", genres=["RPG"], releaseDate="2027-05-01", trendingScore=20).status_code == 201
    assert create_catalog_game(client, admin_token, "old-tale", genres=["RPG", "Adventure"], releaseDate="2025-02-01", trendingScore=50).status_code == 201
    assert create_catalog_game(client, admin_token, "bad id", title="Bad").status_code == 422

    trending = client.get("/api/v1/discovery/games?section=trending").json()
    assert [g["id"] for g in trending] == ["nebula-run", "old-tale", "future-echo"]
    upcoming = client.get("/api/v1/discovery/games?section=upcoming").json()
    assert [g["id"] for g in upcoming] == ["future-echo"]
    recent = client.get("/api/v1/discovery/games?section=recent").json()
    assert [g["id"] for g in recent] == ["nebula-run", "old-tale"]

    # Recommendations rank shared genres first, then popularity, and exclude owned titles.
    recs = client.get("/api/v1/discovery/recommendations?genres=RPG&exclude=nebula-run").json()
    assert [g["id"] for g in recs][:2] == ["old-tale", "future-echo"]

    detail = client.get("/api/v1/discovery/games/nebula-run")
    assert detail.status_code == 200 and detail.json()["title"] == "Nebula Run"
    assert client.get("/api/v1/discovery/games/missing").status_code == 404

    deleted = client.delete("/api/v1/admin/catalog/future-echo", headers=headers(admin_token))
    assert deleted.status_code == 204
    assert client.get("/api/v1/discovery/games/future-echo").status_code == 404


def test_package_submission_moderation_and_reviews(client, app):
    admin = register(client, email="admin@example.com", display_name="Admin")
    author = register(client, email="author@example.com", display_name="Maker")
    other = register(client, email="other@example.com", display_name="Player")
    make_admin(app, admin["user"]["id"])
    a_headers, o_headers, admin_headers = headers(author["accessToken"]), headers(other["accessToken"]), headers(admin["accessToken"])

    payload = {
        "kind": "extension",
        "name": "Playtime Pulse",
        "version": "1.0.0",
        "description": "A small dashboard widget.",
        "manifest": {"schemaVersion": "1.0", "id": "playtime-pulse", "apiVersion": "1", "permissions": ["library.read"]},
        "permissions": ["library.read"],
        "downloadUrl": "https://cdn.nexora.test/playtime-pulse-1.0.0.wasm",
        "sha256": "a" * 64,
    }
    submitted = client.post("/api/v1/registry/packages", json=payload, headers=a_headers)
    assert submitted.status_code == 201
    package = submitted.json()
    assert package["status"] == "pending" and package["verifiedPublisher"] is False
    assert package["downloadUrl"].startswith("https://")
    assert client.post("/api/v1/registry/packages", json=payload, headers=a_headers).status_code == 409

    # Pending packages are not public; the author sees them through mine=true.
    assert client.get("/api/v1/registry/packages").json() == []
    assert client.get("/api/v1/registry/packages?mine=true", headers=o_headers).json() == []
    assert [p["id"] for p in client.get("/api/v1/registry/packages?mine=true", headers=a_headers).json()] == [package["id"]]
    assert client.get(f"/api/v1/registry/packages/{package['id']}", headers=o_headers).status_code == 404

    # Only admins moderate.
    assert client.post(f"/api/v1/admin/packages/{package['id']}/moderation", json={"status": "published"}, headers=a_headers).status_code == 403
    published = client.post(
        f"/api/v1/admin/packages/{package['id']}/moderation",
        json={"status": "published", "verifiedPublisher": True},
        headers=admin_headers,
    )
    assert published.status_code == 200
    assert published.json()["status"] == "published" and published.json()["verifiedPublisher"] is True
    listing = client.get("/api/v1/registry/packages?kind=extension").json()
    assert len(listing) == 1 and listing[0]["author"]["displayName"] == "Maker"
    assert listing[0]["ratingCount"] == 0 and listing[0]["ratingAverage"] is None

    # Reviews: upsert by user, aggregate, validation.
    first = client.post(f"/api/v1/registry/packages/{package['id']}/reviews", json={"rating": 4, "body": "Useful."}, headers=o_headers)
    assert first.status_code == 200
    second = client.post(f"/api/v1/registry/packages/{package['id']}/reviews", json={"rating": 5, "body": "Even better now."}, headers=o_headers)
    assert second.status_code == 200
    client.post(f"/api/v1/registry/packages/{package['id']}/reviews", json={"rating": 3, "body": "Okay."}, headers=a_headers)
    assert client.post(f"/api/v1/registry/packages/{package['id']}/reviews", json={"rating": 6}, headers=o_headers).status_code == 422
    reviews = client.get(f"/api/v1/registry/packages/{package['id']}/reviews").json()
    assert len(reviews) == 2 and {r["rating"] for r in reviews} == {5, 3}
    updated = client.get(f"/api/v1/registry/packages/{package['id']}", headers=o_headers).json()
    assert updated["ratingAverage"] == 4.0 and updated["ratingCount"] == 2
    assert "email" not in str(reviews)


def test_package_submission_validation_and_moderation_clears_unverified_badge(client, app):
    admin = register(client, email="admin@example.com")
    author = register(client, email="author@example.com")
    make_admin(app, admin["user"]["id"])
    a_headers, admin_headers = headers(author["accessToken"]), headers(admin["accessToken"])

    base = {"kind": "extension", "name": "Bad Package", "version": "1.0.0", "manifest": {}, "permissions": ["root.everything"]}
    assert client.post("/api/v1/registry/packages", json=base, headers=a_headers).status_code == 422, "unknown capability rejected"
    assert client.post("/api/v1/registry/packages", json={**base, "kind": "theme", "permissions": ["library.read"]}, headers=a_headers).status_code == 422
    assert client.post("/api/v1/registry/packages", json={**base, "permissions": [], "downloadUrl": "http://insecure.test/a.wasm"}, headers=a_headers).status_code == 422
    assert client.post("/api/v1/registry/packages", json={**base, "permissions": [], "sha256": "xyz"}, headers=a_headers).status_code == 422

    good = client.post(
        "/api/v1/registry/packages",
        json={"kind": "theme", "name": "Plum Dusk", "version": "1.0.0", "manifest": {"schemaVersion": "1.0", "id": "plum-dusk"}, "permissions": []},
        headers=a_headers,
    ).json()
    published = client.post(
        f"/api/v1/admin/packages/{good['id']}/moderation", json={"status": "published", "verifiedPublisher": True}, headers=admin_headers
    ).json()
    assert published["verifiedPublisher"] is True
    rejected = client.post(
        f"/api/v1/admin/packages/{good['id']}/moderation", json={"status": "rejected", "verifiedPublisher": True}, headers=admin_headers
    ).json()
    assert rejected["status"] == "rejected" and rejected["verifiedPublisher"] is False
    assert client.get("/api/v1/registry/packages").json() == []
