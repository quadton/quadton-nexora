"""Root ASGI entry point for Vercel's FastAPI framework preset.

Vercel finds the FastAPI instance named ``app`` in ``main.py`` at the project
root (the project root is ``services/cloud``) and serves the whole app as one
function. Every request keeps its original path, so ``vercel.json`` must not
rewrite paths to this file. Settings are read from environment variables when
the function loads. Alembic migrations stay a command-line step and never run
at import time.
"""

from app.main import create_app

app = create_app()
