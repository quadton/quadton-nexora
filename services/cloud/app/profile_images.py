"""Profile picture and banner validation shared by the profile routes and sync pushes."""

from __future__ import annotations

import base64
import binascii

from fastapi import HTTPException, status

ALLOWED_IMAGE_TYPES = ("image/png", "image/jpeg", "image/webp")
IMAGE_KIND_LABEL = {"avatar": "Profile picture", "banner": "Banner"}


class ProfileImageError(ValueError):
    """Raised when image data fails validation. Carries a clear message for the client."""


def sniff_image_type(data: bytes) -> str | None:
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "image/png"
    if data.startswith(b"\xff\xd8\xff"):
        return "image/jpeg"
    if len(data) >= 12 and data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return "image/webp"
    return None


def size_message(kind: str, max_bytes: int) -> str:
    label = IMAGE_KIND_LABEL.get(kind, "Image")
    if max_bytes % (1024 * 1024) == 0:
        limit = f"{max_bytes // (1024 * 1024)} MB"
    else:
        limit = f"{max_bytes // 1024} KB"
    return f"{label} must be {limit} or smaller."


_size_message = size_message


def validate_image_bytes(data: bytes, content_type: str | None, *, kind: str, max_bytes: int) -> str:
    """Validates image bytes and returns the normalized content type."""
    if len(data) == 0:
        raise ProfileImageError("Choose a PNG, JPEG, or WebP image.")
    if len(data) > max_bytes:
        raise ProfileImageError(_size_message(kind, max_bytes))
    normalized = (content_type or "").split(";")[0].strip().lower()
    if normalized not in ALLOWED_IMAGE_TYPES:
        raise ProfileImageError("Use a PNG, JPEG, or WebP image.")
    sniffed = sniff_image_type(data)
    if sniffed is None:
        raise ProfileImageError("This file is not a valid PNG, JPEG, or WebP image.")
    if sniffed != normalized:
        raise ProfileImageError("The image content does not match its declared type.")
    return normalized


def decode_data_url(data_url: str, *, kind: str, max_bytes: int) -> tuple[bytes, str]:
    """Decodes ``data:image/<type>;base64,...`` and validates the size and magic bytes."""
    if not isinstance(data_url, str) or not data_url.startswith("data:") or ";base64," not in data_url:
        raise ProfileImageError("Choose a PNG, JPEG, or WebP image.")
    header, payload = data_url.split(";base64,", 1)
    mime = header[len("data:"):].strip().lower()
    if mime not in ALLOWED_IMAGE_TYPES:
        raise ProfileImageError("Use a PNG, JPEG, or WebP image.")
    if not payload:
        raise ProfileImageError("Choose a PNG, JPEG, or WebP image.")
    try:
        data = base64.b64decode(payload, validate=True)
    except (binascii.Error, ValueError):
        raise ProfileImageError("The image data could not be read. Choose another PNG, JPEG, or WebP image.") from None
    return data, validate_image_bytes(data, mime, kind=kind, max_bytes=max_bytes)


def encode_data_url(data: bytes, content_type: str) -> str:
    return f"data:{content_type};base64,{base64.b64encode(data).decode('ascii')}"


def image_error_status(exc: ProfileImageError, *, kind: str, max_bytes: int) -> int:
    message = str(exc)
    if message == _size_message(kind, max_bytes):
        return status.HTTP_413_REQUEST_ENTITY_TOO_LARGE
    if message == "Use a PNG, JPEG, or WebP image.":
        return status.HTTP_415_UNSUPPORTED_MEDIA_TYPE
    return status.HTTP_422_UNPROCESSABLE_ENTITY


def image_http_error(exc: ProfileImageError, *, kind: str, max_bytes: int) -> HTTPException:
    return HTTPException(status_code=image_error_status(exc, kind=kind, max_bytes=max_bytes), detail=str(exc))


def sync_payload_image_limits(settings) -> dict[str, int]:
    return {"avatar": settings.max_avatar_bytes, "banner": settings.max_banner_bytes}
