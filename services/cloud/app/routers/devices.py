from fastapi import APIRouter, Depends, HTTPException, Response, status
from sqlalchemy import select, update
from sqlalchemy.orm import Session

from ..deps import AuthContext, get_db
from ..models import AuthSession, Device, utcnow
from ..ratelimit import user_rate_limit
from ..schemas import DeviceOut

router = APIRouter(prefix="/devices", tags=["devices"])
require_api_limit = user_rate_limit("api")


@router.get("", response_model=list[DeviceOut])
def list_devices(auth: AuthContext = Depends(require_api_limit), db: Session = Depends(get_db)) -> list[DeviceOut]:
    devices = db.scalars(
        select(Device).where(Device.user_id == auth.user.id, Device.revoked_at.is_(None)).order_by(Device.last_seen_at.desc())
    ).all()
    return [DeviceOut.model_validate(device) for device in devices]


@router.delete("/{device_id}", status_code=status.HTTP_204_NO_CONTENT)
def revoke_device(device_id: str, auth: AuthContext = Depends(require_api_limit), db: Session = Depends(get_db)) -> Response:
    device = db.get(Device, device_id)
    if device is None or device.user_id != auth.user.id or device.revoked_at is not None:
        raise HTTPException(status_code=status.HTTP_404_NOT_FOUND, detail="Device not found")
    now = utcnow()
    device.revoked_at = now
    db.execute(
        update(AuthSession)
        .where(AuthSession.device_id == device.id, AuthSession.revoked_at.is_(None))
        .values(revoked_at=now)
    )
    db.commit()
    return Response(status_code=status.HTTP_204_NO_CONTENT)
