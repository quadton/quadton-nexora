"""Small helpers that keep secrets out of logs."""

from __future__ import annotations

import logging
import re
import traceback
from collections.abc import Iterable

# scheme://user:password@host -> scheme://user:[redacted]@host
_URL_CREDENTIALS = re.compile(r"(?P<scheme>[a-zA-Z][a-zA-Z0-9+.-]*://)(?P<user>[^/@\s:]+):(?P<password>[^/@\s]*)@")
_BEARER = re.compile(r"(?i)(bearer\s+)[A-Za-z0-9._~+/=-]+")


def redact_text(text: str, secrets: Iterable[str] = ()) -> str:
    """Masks known secret values, URL passwords, and bearer tokens in a string."""
    result = text
    for secret in secrets:
        if secret and len(secret) >= 4:
            result = result.replace(secret, "[redacted]")
    result = _URL_CREDENTIALS.sub(lambda match: f"{match.group('scheme')}{match.group('user')}:[redacted]@", result)
    result = _BEARER.sub(r"\1[redacted]", result)
    return result


class SecretRedactingFilter(logging.Filter):
    """Logging filter that redacts known secrets, database passwords, and bearer tokens."""

    def __init__(self, secrets: Iterable[str] = ()) -> None:
        super().__init__()
        self.secrets = tuple(secret for secret in secrets if secret)

    def filter(self, record: logging.LogRecord) -> bool:
        try:
            message = record.getMessage()
        except Exception:  # pragma: no cover - malformed record formatting
            return True
        record.msg = redact_text(message, self.secrets)
        record.args = ()
        if record.exc_info:
            trace = "".join(traceback.format_exception(*record.exc_info))
            record.exc_text = redact_text(trace, self.secrets)
        return True
