import { avatarUrl, initialsOf, userDisplayName } from "@/lib/format";
import { AssetImg } from "./AssetImg";

export interface AvatarUser {
  id: string;
  username: string;
  global_name?: string | null;
  avatar?: string | null;
}

interface UserAvatarProps {
  user: AvatarUser;
  /** Square size in px. */
  size?: number;
  className?: string;
}

/** Discord avatar with the CDN default / initials fallback. */
export function UserAvatar({ user, size = 28, className }: UserAvatarProps) {
  const display = userDisplayName(user);
  const src = avatarUrl(user.id, user.avatar);
  return (
    <AssetImg
      src={src}
      alt=""
      className={["dea-avatar", className].filter(Boolean).join(" ")}
      fallback={<span className="dea-avatar-initials">{initialsOf(display)}</span>}
      style={{ width: size, height: size, fontSize: Math.max(10, Math.round(size * 0.38)) }}
    />
  );
}

/** Guild icon with an initials fallback (null when no icon hash exists). */
export function GuildIcon({
  guildId,
  name,
  icon,
  size = 44,
  className,
}: {
  guildId: string;
  name: string;
  icon: string | null;
  size?: number;
  className?: string;
}) {
  const src = icon
    ? `https://cdn.discordapp.com/icons/${encodeURIComponent(guildId)}/${encodeURIComponent(icon)}.webp?size=64`
    : null;
  return (
    <AssetImg
      src={src}
      alt=""
      className={["dea-guild-icon", className].filter(Boolean).join(" ")}
      fallback={<span className="dea-guild-icon-initials">{initialsOf(name)}</span>}
      style={{ width: size, height: size, fontSize: Math.max(12, Math.round(size * 0.36)) }}
    />
  );
}
