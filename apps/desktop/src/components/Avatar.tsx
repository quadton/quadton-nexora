import { initials } from "../lib/format";

interface AvatarProps {
  name: string;
  color: string;
  /** PNG/JPEG/WebP data URL. When missing, initials show on the avatar color. */
  image?: string | null;
  size?: "sm" | "lg";
  className?: string;
}

/** Shared avatar: an uploaded picture when set, otherwise initials on the avatar color. */
export function Avatar({ name, color, image, size, className }: AvatarProps) {
  const classes = ["avatar", size ? `avatar-${size}` : "", className].filter(Boolean).join(" ");
  return (
    <span className={classes} style={{ background: color }} aria-hidden="true">
      {image ? <img src={image} alt="" /> : initials(name)}
    </span>
  );
}
