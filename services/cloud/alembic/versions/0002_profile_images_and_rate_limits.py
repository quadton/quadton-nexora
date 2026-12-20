"""profile images and rate limits

Revision ID: 0002_profile_images
Revises: 0001_initial
Create Date: 2026-12-20 00:30:00.000000
"""
from typing import Sequence, Union

from alembic import op
import sqlalchemy as sa

revision: str = "0002_profile_images"
down_revision: Union[str, Sequence[str], None] = "0001_initial"
branch_labels: Union[str, Sequence[str], None] = None
depends_on: Union[str, Sequence[str], None] = None


def upgrade() -> None:
    with op.batch_alter_table("profiles", schema=None) as batch_op:
        batch_op.add_column(sa.Column("avatar_data", sa.LargeBinary(), nullable=True))
        batch_op.add_column(sa.Column("avatar_content_type", sa.String(length=32), nullable=True))
        batch_op.add_column(sa.Column("avatar_updated_at", sa.DateTime(timezone=True), nullable=True))
        batch_op.add_column(sa.Column("banner_data", sa.LargeBinary(), nullable=True))
        batch_op.add_column(sa.Column("banner_content_type", sa.String(length=32), nullable=True))
        batch_op.add_column(sa.Column("banner_updated_at", sa.DateTime(timezone=True), nullable=True))

    op.create_table(
        "rate_limit_buckets",
        sa.Column("bucket", sa.String(length=160), nullable=False),
        sa.PrimaryKeyConstraint("bucket"),
    )
    op.create_table(
        "rate_limit_hits",
        sa.Column("id", sa.Integer(), autoincrement=True, nullable=False),
        sa.Column("bucket", sa.String(length=160), nullable=False),
        sa.Column("created_at", sa.Float(), nullable=False),
        sa.PrimaryKeyConstraint("id"),
    )
    with op.batch_alter_table("rate_limit_hits", schema=None) as batch_op:
        batch_op.create_index(batch_op.f("ix_rate_limit_hits_bucket"), ["bucket"], unique=False)
        batch_op.create_index(batch_op.f("ix_rate_limit_hits_created_at"), ["created_at"], unique=False)


def downgrade() -> None:
    with op.batch_alter_table("rate_limit_hits", schema=None) as batch_op:
        batch_op.drop_index(batch_op.f("ix_rate_limit_hits_created_at"))
        batch_op.drop_index(batch_op.f("ix_rate_limit_hits_bucket"))
    op.drop_table("rate_limit_hits")
    op.drop_table("rate_limit_buckets")
    with op.batch_alter_table("profiles", schema=None) as batch_op:
        batch_op.drop_column("banner_updated_at")
        batch_op.drop_column("banner_content_type")
        batch_op.drop_column("banner_data")
        batch_op.drop_column("avatar_updated_at")
        batch_op.drop_column("avatar_content_type")
        batch_op.drop_column("avatar_data")
