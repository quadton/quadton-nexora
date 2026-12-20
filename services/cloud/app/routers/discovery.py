from typing import Literal

from fastapi import APIRouter, Depends, HTTPException, Query, Response, status
from sqlalchemy import delete, select
from sqlalchemy.orm import Session

from ..deps import AuthContext, get_db, require_admin
from ..models import CatalogGame, utcnow
from ..ratelimit import ip_rate_limit, user_rate_limit
from ..schemas import CatalogGameIn, CatalogGameOut

router = APIRouter(tags=["discovery"])
public_ip_limit = ip_rate_limit("discovery")
require_api_limit = user_rate_limit("api")


@router.get("/discovery/games", response_model=list[CatalogGameOut])
def list_catalog(
    section: Literal["trending", "upcoming", "recent", "all"] = Query(default="trending"),
    limit: int = Query(default=24, ge=1, le=100),
    db: Session = Depends(get_db),
    _limit: None = Depends(public_ip_limit),
) -> list[CatalogGame]:
    today = utcnow().date()
    stmt = select(CatalogGame)
    if section == "upcoming":
        stmt = stmt.where(CatalogGame.release_date.is_not(None), CatalogGame.release_date > today).order_by(CatalogGame.release_date.asc())
    elif section == "recent":
        stmt = stmt.where(CatalogGame.release_date.is_not(None), CatalogGame.release_date <= today).order_by(CatalogGame.release_date.desc())
    elif section == "trending":
        stmt = stmt.order_by(CatalogGame.trending_score.desc(), CatalogGame.title.asc())
    else:
        stmt = stmt.order_by(CatalogGame.title.asc())
    return list(db.scalars(stmt.limit(limit)).all())


@router.get("/discovery/games/{game_id}", response_model=CatalogGameOut)
def get_catalog_game(
    game_id: str,
    db: Session = Depends(get_db),
    _limit: None = Depends(public_ip_limit),
) -> CatalogGame:
    game = db.get(CatalogGame, game_id)
    if game is None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Game not found in the discovery catalog")
    return game


@router.get("/discovery/recommendations", response_model=list[CatalogGameOut])
def recommendations(
    genres: str = Query(default="", max_length=300, description="Comma-separated genres from the local library"),
    exclude: str = Query(default="", max_length=1200, description="Comma-separated catalog ids the user already owns"),
    limit: int = Query(default=8, ge=1, le=24),
    db: Session = Depends(get_db),
    _limit: None = Depends(public_ip_limit),
) -> list[CatalogGame]:
    wanted = {g.strip().lower() for g in genres.split(",") if g.strip()}
    excluded = {g.strip() for g in exclude.split(",") if g.strip()}
    games = [game for game in db.scalars(select(CatalogGame)).all() if game.id not in excluded]

    def score(game: CatalogGame) -> tuple[int, int, str]:
        shared = len(wanted & {str(g).lower() for g in (game.genres or [])})
        return (-shared, -game.trending_score, game.title.lower())

    games.sort(key=score)
    return games[:limit]


@router.post("/admin/catalog", response_model=CatalogGameOut, status_code=status.HTTP_201_CREATED)
def upsert_catalog_game(
    payload: CatalogGameIn,
    _admin: AuthContext = Depends(require_admin),
    _limit: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
) -> CatalogGame:
    now = utcnow()
    game = db.get(CatalogGame, payload.id)
    data = payload.model_dump()
    if game is None:
        game = CatalogGame(**data, created_at=now, updated_at=now)
        db.add(game)
    else:
        for key, value in data.items():
            setattr(game, key, value)
        game.updated_at = now
    db.commit()
    return game


@router.delete("/admin/catalog/{game_id}", status_code=status.HTTP_204_NO_CONTENT)
def delete_catalog_game(
    game_id: str,
    _admin: AuthContext = Depends(require_admin),
    _limit: AuthContext = Depends(require_api_limit),
    db: Session = Depends(get_db),
) -> Response:
    result = db.execute(delete(CatalogGame).where(CatalogGame.id == game_id))
    if result.rowcount == 0:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Game not found in the discovery catalog")
    db.commit()
    return Response(status_code=status.HTTP_204_NO_CONTENT)
