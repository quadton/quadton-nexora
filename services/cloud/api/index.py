"""Vercel Python serverless entry point for the Quadton Nexora cloud API.

Deploy with the Vercel project Root Directory set to ``services/cloud``. ``vercel.json`` rewrites
every path to this function, which exports the ASGI application as ``app``.
"""

from __future__ import annotations

import sys
from pathlib import Path

# Vercel runs this file from ``api/``. Add the service root so ``app`` can be imported.
SERVICE_ROOT = Path(__file__).resolve().parents[1]
if str(SERVICE_ROOT) not in sys.path:
    sys.path.insert(0, str(SERVICE_ROOT))

from app.main import create_app  # noqa: E402

# Settings are read from environment variables when the function first loads. Alembic migrations
# are run from the command line against the hosted database, never at import time.
app = create_app()
