from conftest import headers, register


def item(entity_type: str, entity_id: str, payload: dict, base_version: int = 0, operation: str = "upsert") -> dict:
    return {
        "entityType": entity_type,
        "entityId": entity_id,
        "operation": operation,
        "baseVersion": base_version,
        "payload": payload,
    }


def backlog_payload(game_id: str, status: str = "playing", updated_at: str = "2026-05-01T10:00:00.000Z") -> dict:
    return {
        "gameId": game_id,
        "status": status,
        "progressPercent": 25,
        "notes": "private note",
        "startedAt": None,
        "completedAt": None,
        "updatedAt": updated_at,
        "deleted": False,
    }


def push(client, token: str, items: list[dict]):
    return client.post("/api/v1/sync/push", json={"items": items}, headers=headers(token))


def test_push_pull_incremental_and_optimistic_concurrency(client):
    session = register(client)
    token = session["accessToken"]
    first = push(client, token, [item("backlog", "game-1", backlog_payload("game-1"))])
    assert first.status_code == 200
    assert first.json()["results"] == [{"entityType": "backlog", "entityId": "game-1", "status": "applied", "version": 1, "record": None, "error": None}]

    pulled = client.get("/api/v1/sync/pull?after=0", headers=headers(token))
    assert pulled.status_code == 200
    body = pulled.json()
    assert body["hasMore"] is False
    assert len(body["records"]) == 1
    record = body["records"][0]
    assert record["seq"] == body["nextCursor"]
    assert record["entityType"] == "backlog" and record["version"] == 1 and record["deleted"] is False
    assert record["payload"]["status"] == "playing"

    updated = push(client, token, [item("backlog", "game-1", backlog_payload("game-1", "completed", "2026-05-02T10:00:00.000Z"), base_version=1)])
    assert updated.json()["results"][0]["status"] == "applied"
    assert updated.json()["results"][0]["version"] == 2

    stale = push(client, token, [item("backlog", "game-1", backlog_payload("game-1", "abandoned", "2026-05-03T10:00:00.000Z"), base_version=1)])
    result = stale.json()["results"][0]
    assert result["status"] == "conflict"
    assert result["version"] == 2
    assert result["record"]["payload"]["status"] == "completed"

    # Stale write did not modify the stored record.
    latest = client.get(f"/api/v1/sync/pull?after={body['nextCursor']}", headers=headers(token)).json()
    assert len(latest["records"]) == 1
    assert latest["records"][0]["payload"]["status"] == "completed"


def test_new_entity_with_nonzero_base_version_conflicts(client):
    token = register(client)["accessToken"]
    response = push(client, token, [item("favorite", "ghost", {"gameId": "ghost", "favorited": True, "updatedAt": "2026-05-01T10:00:00.000Z"}, base_version=3)])
    result = response.json()["results"][0]
    assert result["status"] == "conflict"
    assert result["version"] == 0


def test_sync_is_scoped_per_user(client):
    alice = register(client, email="alice@example.com")["accessToken"]
    bob = register(client, email="bob@example.com")["accessToken"]
    push(client, alice, [item("favorite", "shared-id", {"gameId": "shared-id", "favorited": True, "updatedAt": "2026-05-01T10:00:00.000Z"})])
    bob_pull = client.get("/api/v1/sync/pull?after=0", headers=headers(bob)).json()
    assert bob_pull["records"] == []
    bob_push = push(client, bob, [item("favorite", "shared-id", {"gameId": "shared-id", "favorited": False, "updatedAt": "2026-05-01T10:01:00.000Z"})])
    assert bob_push.json()["results"][0]["status"] == "applied"
    assert bob_push.json()["results"][0]["version"] == 1
    alice_pull = client.get("/api/v1/sync/pull?after=0", headers=headers(alice)).json()
    assert alice_pull["records"][0]["payload"]["favorited"] is True


def test_pull_supports_pagination_without_gaps(client):
    token = register(client)["accessToken"]
    items = [
        item("favorite", f"game-{i}", {"gameId": f"game-{i}", "favorited": True, "updatedAt": f"2026-05-01T10:0{i}:00.000Z"})
        for i in range(3)
    ]
    assert push(client, token, items).status_code == 200
    page1 = client.get("/api/v1/sync/pull?after=0&limit=2", headers=headers(token)).json()
    assert len(page1["records"]) == 2 and page1["hasMore"] is True
    page2 = client.get(f"/api/v1/sync/pull?after={page1['nextCursor']}&limit=2", headers=headers(token)).json()
    assert len(page2["records"]) == 1 and page2["hasMore"] is False
    seqs = [r["seq"] for r in page1["records"] + page2["records"]]
    assert seqs == sorted(seqs) and len(set(seqs)) == 3
    empty = client.get(f"/api/v1/sync/pull?after={page2['nextCursor']}", headers=headers(token)).json()
    assert empty["records"] == [] and empty["hasMore"] is False
    assert empty["nextCursor"] == page2["nextCursor"]


def test_delete_is_a_tombstone_and_can_be_applied(client):
    token = register(client)["accessToken"]
    push(client, token, [item("collection", "col-1", {
        "id": "col-1", "name": "Weekend", "description": None, "color": None,
        "gameIds": ["game-1"], "createdAt": "2026-05-01T10:00:00.000Z", "updatedAt": "2026-05-01T10:00:00.000Z", "deleted": False,
    })])
    deleted = push(client, token, [item("collection", "col-1", {"deleted": True, "updatedAt": "2026-05-01T11:00:00.000Z"}, base_version=1, operation="delete")])
    assert deleted.json()["results"][0]["status"] == "applied"
    records = client.get("/api/v1/sync/pull?after=0", headers=headers(token)).json()["records"]
    assert records[0]["deleted"] is True and records[0]["version"] == 2


def test_installation_data_is_rejected_by_the_sync_contract(client):
    token = register(client)["accessToken"]
    good = item("favorite", "game-1", {"gameId": "game-1", "favorited": True, "updatedAt": "2026-05-01T10:00:00.000Z"})
    bad = item("library_game", "game-2", {
        "game": {"id": "game-2", "canonicalTitle": "Game Two", "genres": [], "installPath": "/home/user/secret"},
        "identities": [], "updatedAt": "2026-05-01T10:00:00.000Z", "deleted": False,
    })
    response = push(client, token, [good, bad, item("device", "d1", {"updatedAt": "2026-05-01T10:00:00.000Z"})])
    assert response.status_code == 200
    results = response.json()["results"]
    assert results[0]["status"] == "applied"
    assert results[1]["status"] == "rejected" and "installPath" in results[1]["error"]
    assert results[2]["status"] == "rejected"
    records = client.get("/api/v1/sync/pull?after=0", headers=headers(token)).json()["records"]
    assert [r["entityId"] for r in records] == ["game-1"]


def test_payload_identity_mismatch_and_invalid_status_are_rejected(client):
    token = register(client)["accessToken"]
    response = push(client, token, [
        item("backlog", "game-1", backlog_payload("other-game")),
        item("backlog", "game-2", {**backlog_payload("game-2"), "status": "finished"}),
        item("backlog", "game-3", backlog_payload("game-3")),
    ])
    statuses = [r["status"] for r in response.json()["results"]]
    assert statuses == ["rejected", "rejected", "applied"]
    assert client.get("/api/v1/sync/pull?after=0", headers=headers(token)).json()["records"][0]["entityId"] == "game-3"


def test_duplicate_entity_in_one_batch_and_oversized_batches_are_refused(client):
    token = register(client)["accessToken"]
    one = item("favorite", "g", {"gameId": "g", "favorited": True, "updatedAt": "2026-05-01T10:00:00.000Z"})
    assert push(client, token, [one, one]).status_code == 422
    too_many = [item("favorite", f"g{i}", {"gameId": f"g{i}", "favorited": True, "updatedAt": "2026-05-01T10:00:00.000Z"}) for i in range(101)]
    assert push(client, token, too_many).status_code == 422


def test_backlog_activity_is_only_published_after_opt_in(app, client):
    alice = register(client, email="alice@example.com", display_name="Alice")
    bob = register(client, email="bob@example.com", display_name="Bob")
    a_headers, b_headers = headers(alice["accessToken"]), headers(bob["accessToken"])
    request = client.post("/api/v1/friends/requests", json={"addresseeId": bob["user"]["id"]}, headers=a_headers).json()
    assert client.post(f"/api/v1/friends/requests/{request['id']}/accept", headers=b_headers).status_code == 200

    # Defaults are private: no activity event is published.
    push(client, alice["accessToken"], [item("backlog", "game-1", backlog_payload("game-1"))])
    assert client.get("/api/v1/feed", headers=b_headers).json() == []

    # Alice opts into sharing activity with friends.
    patch = client.patch("/api/v1/me/profile", json={"shareActivity": True, "visibility": "friends"}, headers=a_headers)
    assert patch.status_code == 200 and patch.json()["shareActivity"] is True
    push(client, alice["accessToken"], [item("backlog", "game-2", backlog_payload("game-2", "completed", "2026-05-02T10:00:00.000Z"))])
    feed = client.get("/api/v1/feed", headers=b_headers).json()
    assert len(feed) == 1
    assert feed[0]["kind"] == "backlog_updated"
    assert feed[0]["payload"] == {"gameId": "game-2", "status": "completed", "progressPercent": 25}
    assert "private note" not in str(feed)

    # A stranger does not see Alice's activity.
    carol = register(client, email="carol@example.com")
    assert client.get("/api/v1/feed", headers=headers(carol["accessToken"])).json() == []
