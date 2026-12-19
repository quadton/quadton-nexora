from conftest import headers, register


def test_profiles_are_private_by_default_and_visibility_controls_access(client):
    alice = register(client, email="alice@example.com", display_name="Alice")
    bob = register(client, email="bob@example.com", display_name="Bob")
    a_headers, b_headers = headers(alice["accessToken"]), headers(bob["accessToken"])

    # Own profile includes privacy controls and share flags are off by default.
    own = client.get(f"/api/v1/users/{alice['user']['id']}/profile", headers=a_headers).json()
    assert own["relationship"] == "self" and own["restricted"] is False
    assert own["profile"]["visibility"] == "friends"
    assert own["profile"]["sharePlaytime"] is False and own["profile"]["shareActivity"] is False

    # Default "friends" excludes a stranger, and no profile fields leak.
    stranger = client.get(f"/api/v1/users/{alice['user']['id']}/profile", headers=b_headers).json()
    assert stranger["restricted"] is True
    assert stranger["relationship"] == "none"
    assert "profile" not in stranger
    assert "email" not in str(stranger)

    # Public exposes the profile, but still never the email.
    updated = client.patch("/api/v1/me/profile", json={"visibility": "public", "bio": "Backlog archaeologist"}, headers=a_headers).json()
    assert updated["bio"] == "Backlog archaeologist"
    public = client.get(f"/api/v1/users/{alice['user']['id']}/profile", headers=b_headers).json()
    assert public["restricted"] is False and public["profile"]["bio"] == "Backlog archaeologist"
    assert "email" not in str(public)

    client.patch("/api/v1/me/profile", json={"visibility": "private"}, headers=a_headers)
    private = client.get(f"/api/v1/users/{alice['user']['id']}/profile", headers=b_headers).json()
    assert private["restricted"] is True and "profile" not in private


def test_friend_request_accept_and_remove_flow(client):
    alice = register(client, email="alice@example.com", display_name="Alice")
    bob = register(client, email="bob@example.com", display_name="Bob")
    a_headers, b_headers = headers(alice["accessToken"]), headers(bob["accessToken"])

    assert client.post("/api/v1/friends/requests", json={"addresseeId": alice["user"]["id"]}, headers=a_headers).status_code == 422
    assert client.post("/api/v1/friends/requests", json={"addresseeId": "missing"}, headers=a_headers).status_code == 404

    created = client.post("/api/v1/friends/requests", json={"addresseeId": bob["user"]["id"]}, headers=a_headers)
    assert created.status_code == 201
    request = created.json()
    assert request["status"] == "pending" and request["direction"] == "outgoing"
    assert request["user"]["displayName"] == "Bob"
    assert "email" not in str(request)

    # Duplicate or reverse requests are refused while one exists pending.
    assert client.post("/api/v1/friends/requests", json={"addresseeId": bob["user"]["id"]}, headers=a_headers).status_code == 409
    assert client.post("/api/v1/friends/requests", json={"addresseeId": alice["user"]["id"]}, headers=b_headers).status_code == 409

    # Only the addressee can accept.
    assert client.post(f"/api/v1/friends/requests/{request['id']}/accept", headers=a_headers).status_code == 404
    accepted = client.post(f"/api/v1/friends/requests/{request['id']}/accept", headers=b_headers)
    assert accepted.status_code == 200 and accepted.json()["status"] == "accepted"
    assert accepted.json()["direction"] == "incoming"

    a_list = client.get("/api/v1/friends", headers=a_headers).json()
    b_list = client.get("/api/v1/friends", headers=b_headers).json()
    assert a_list[0]["user"]["displayName"] == "Bob" and a_list[0]["status"] == "accepted"
    assert b_list[0]["user"]["displayName"] == "Alice" and b_list[0]["status"] == "accepted"

    # Friends can see a friends-only profile.
    profile = client.get(f"/api/v1/users/{alice['user']['id']}/profile", headers=b_headers).json()
    assert profile["relationship"] == "friends" and profile["restricted"] is False

    # Outsiders cannot remove or accept the friendship.
    carol = register(client, email="carol@example.com")
    c_headers = headers(carol["accessToken"])
    assert client.delete(f"/api/v1/friends/{request['id']}", headers=c_headers).status_code == 404
    assert client.delete(f"/api/v1/friends/{request['id']}", headers=a_headers).status_code == 204
    assert client.get("/api/v1/friends", headers=a_headers).json() == []


def test_profile_update_validates_fields(client):
    session = register(client)
    h = headers(session["accessToken"])
    assert client.patch("/api/v1/me/profile", json={"avatarColor": "lime"}, headers=h).status_code == 422
    assert client.patch("/api/v1/me/profile", json={"displayName": "   "}, headers=h).status_code == 422
    assert client.patch("/api/v1/me/profile", json={"bio": "x" * 281}, headers=h).status_code == 422
    ok = client.patch("/api/v1/me/profile", json={"displayName": "Renamed", "avatarColor": "#C5F36A"}, headers=h)
    assert ok.status_code == 200
    assert client.get("/api/v1/auth/me", headers=h).json()["displayName"] == "Renamed"
