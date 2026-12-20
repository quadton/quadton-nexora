import { Activity, Eye, EyeOff, Heart, Info, Layers, LockKeyhole, ShieldCheck, Trophy, Users } from "lucide-react";
import { Avatar } from "../components/Avatar";
import { formatPlaytime, formatRelative } from "../lib/format";
import type { ProfileSettings, Visibility } from "../types";
import { useApp, useSnapshot } from "../state/AppContext";

const VISIBILITY_COPY: Record<Visibility, { label: string; detail: string }> = {
  private: { label: "Private", detail: "Only you can see your profile. Nothing is shared, whatever the switches below say." },
  friends: { label: "Friends only", detail: "People you have accepted as friends can see the sections you enable." },
  public: { label: "Public", detail: "Anyone with a Nexora account can see the sections you enable." },
};

export function FriendsPage() {
  const snapshot = useSnapshot();
  const { bridge, run } = useApp();
  const profile = snapshot.profile;
  const socialActive = profile.visibility !== "private";

  const update = async (patch: Partial<Pick<ProfileSettings, "visibility" | "sharePlaytime" | "shareAchievements" | "shareActivity" | "shareCollections">>, success: string) => {
    await run(() => bridge.updateProfile(patch), { success });
  };

  const shareItems: Array<{ key: "sharePlaytime" | "shareAchievements" | "shareActivity" | "shareCollections"; label: string; detail: string; icon: typeof Eye; sharedLabel: string }> = [
    { key: "sharePlaytime", label: "Detected playtime", detail: "Totals, per-game detected time, and recent sessions.", icon: Activity, sharedLabel: "Playtime visible" },
    { key: "shareAchievements", label: "Achievements", detail: "Unlocked achievements and completion percentages from sources that provide them.", icon: Trophy, sharedLabel: "Achievements visible" },
    { key: "shareActivity", label: "Activity", detail: "Game starts, backlog changes, and completion dates appear in friends’ feeds.", icon: Layers, sharedLabel: "Activity visible" },
    { key: "shareCollections", label: "Shared collections", detail: "Collections you choose to feature on your profile.", icon: Heart, sharedLabel: "Collections visible" },
  ];

  return (
    <div className="page friends-page">
      <header className="page-header">
        <div className="page-header-copy">
          <h1 className="page-title">Friends &amp; activity</h1>
          <p className="page-desc">Social features are optional. New profiles are friends-only with every sharing switch off, and you can change what is visible at any time.</p>
        </div>
      </header>

      <div className="friends-layout">
        <div className="friends-column">
          <section className="panel panel-pad" aria-labelledby="privacy-title">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="privacy-title">Privacy controls</h2>
                <p className="panel-sub">Saved to your profile settings, which sync with your account.</p>
              </div>
              <span className="badge badge-neutral"><LockKeyhole size={12} aria-hidden="true" /> Off by default</span>
            </div>

            <div className="form-stack" style={{ marginTop: 16 }}>
              <div>
                <label className="field-label" htmlFor="profile-visibility">Profile visibility</label>
                <select
                  id="profile-visibility"
                  className="select"
                  value={profile.visibility}
                  onChange={(event) => void update({ visibility: event.target.value as Visibility }, `Profile visibility set to ${VISIBILITY_COPY[event.target.value as Visibility].label.toLowerCase()}.`)}
                >
                  {(["private", "friends", "public"] as Visibility[]).map((value) => (
                    <option key={value} value={value}>{VISIBILITY_COPY[value].label}</option>
                  ))}
                </select>
                <p className="field-hint">{VISIBILITY_COPY[profile.visibility].detail}</p>
              </div>

              <hr className="divider" />

              <div className="share-list">
                {shareItems.map((item) => {
                  const Icon = item.icon;
                  const checked = profile[item.key];
                  return (
                    <div className="switch-row share-row" key={item.key}>
                      <div className="share-copy">
                        <span className="share-icon" aria-hidden="true"><Icon size={15} /></span>
                        <div className="switch-row-copy">
                          <strong>{item.label}</strong>
                          <span>{item.detail}</span>
                        </div>
                      </div>
                      <button
                        type="button"
                        className="switch"
                        role="switch"
                        aria-checked={checked}
                        aria-label={`Share ${item.label.toLowerCase()}`}
                        onClick={() => void update({ [item.key]: !checked }, `${item.label} ${!checked ? "will be shared when your visibility allows it" : "is now hidden"}.`)}
                      />
                    </div>
                  );
                })}
              </div>

              {!socialActive ? (
                <div className="callout">
                  <EyeOff size={15} aria-hidden="true" />
                  <span>Your profile is private. The switches above keep your choices for later, but nothing is visible to anyone else while visibility is private.</span>
                </div>
              ) : (
                <div className="callout accent">
                  <ShieldCheck size={15} aria-hidden="true" />
                  <span>Your profile is visible to <strong>{VISIBILITY_COPY[profile.visibility].label.toLowerCase()}</strong>. Only the switches that are on are shared.</span>
                </div>
              )}
            </div>
          </section>

          <section className="panel panel-pad" aria-labelledby="profile-preview-title">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="profile-preview-title">Profile preview</h2>
                <p className="panel-sub">How your profile appears to other Nexora users.</p>
              </div>
            </div>
            <div className="profile-preview">
              {profile.bannerDataUrl ? (
                <div className="profile-banner">
                  <img src={profile.bannerDataUrl} alt="Profile banner" />
                </div>
              ) : null}
              <div className="profile-preview-head">
                <Avatar name={profile.displayName} color={profile.avatarColor} image={profile.avatarDataUrl} size="lg" />
                <div>
                  <strong>{profile.displayName}</strong>
                  <span>{profile.bio || "No bio yet."}</span>
                </div>
              </div>
              <div className="profile-preview-tags">
                <span className={`badge ${socialActive ? "badge-accent" : "badge-neutral"}`}>
                  {socialActive ? <Eye size={12} aria-hidden="true" /> : <LockKeyhole size={12} aria-hidden="true" />}
                  {VISIBILITY_COPY[profile.visibility].label}
                </span>
                {snapshot.account ? <span className="badge badge-neutral">Nexora member</span> : null}
              </div>
              <ul className="profile-preview-list">
                {shareItems.map((item) => {
                  const visible = socialActive && profile[item.key];
                  return (
                    <li key={item.key}>
                      <span>{item.label}</span>
                      <span className={visible ? "profile-visible" : "faint"}>
                        {visible ? <Eye size={13} aria-hidden="true" /> : <EyeOff size={13} aria-hidden="true" />}
                        {visible ? "Shared" : "Hidden"}
                      </span>
                    </li>
                  );
                })}
              </ul>
            </div>
          </section>
        </div>

        <div className="friends-column">
          <section className="panel panel-pad" aria-labelledby="friends-list-title">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="friends-list-title">Friends</h2>
                <p className="panel-sub">{snapshot.friends.length === 0 ? "No connections yet." : `${snapshot.friends.filter((friend) => friend.status === "friends").length} friends · ${snapshot.friends.filter((friend) => friend.status === "incoming").length} incoming request`}</p>
              </div>
              <span className="badge badge-neutral"><Users size={12} aria-hidden="true" /> {snapshot.mode === "preview" ? "Sample data" : "Cloud social"}</span>
            </div>
            {snapshot.friends.length === 0 ? (
              <div className="empty-state friends-empty">
                <div className="empty-icon"><Users size={20} aria-hidden="true" /></div>
                <h3>No friends yet</h3>
                <p>Friend requests and connections are handled by the cloud social service. This desktop build shows your real list when one is available.</p>
              </div>
            ) : (
              <ul className="friends-list">
                {snapshot.friends.map((friend) => (
                  <li key={friend.id} className="friend-row">
                    <Avatar name={friend.name} color={friend.avatarColor} image={friend.avatarDataUrl} />
                    <div className="friend-copy">
                      <strong>{friend.name} <span className="faint friend-handle">{friend.handle}</span></strong>
                      <span>{friend.favoriteGenre} fan · {formatPlaytime(friend.weekSeconds)} detected this week</span>
                    </div>
                    <span className={`badge ${friend.status === "friends" ? "badge-success" : friend.status === "incoming" ? "badge-warning" : "badge-neutral"}`}>
                      {friend.status === "friends" ? "Friends" : friend.status === "incoming" ? "Request received" : "Request sent"}
                    </span>
                  </li>
                ))}
              </ul>
            )}
            <div className="callout" style={{ marginTop: 14 }}>
              <Info size={15} aria-hidden="true" />
              <span>
                <strong>{snapshot.mode === "preview" ? "Preview sample." : "Friend actions unavailable here."}</strong>{" "}
                {snapshot.mode === "preview"
                  ? "These people are sample profiles to show privacy and sharing states. No social graph is loaded and nothing leaves your device."
                  : "Friend requests and shared collections are served by the cloud API, but sending and accepting requests from the desktop UI is not connected in this build."}
              </span>
            </div>
          </section>

          <section className="panel panel-pad" aria-labelledby="activity-feed-title">
            <div className="widget-head">
              <div>
                <h2 className="panel-title" id="activity-feed-title">Activity feed</h2>
                <p className="panel-sub">Updates friends chose to share. Your own activity is {socialActive && profile.shareActivity ? "shared" : "not shared"}.</p>
              </div>
            </div>
            {snapshot.activityFeed.length === 0 ? (
              <p className="field-hint">No shared activity yet. When friends opt in to sharing, their game milestones appear here.</p>
            ) : (
              <ol className="activity-list">
                {snapshot.activityFeed.map((entry) => (
                  <li key={entry.id} className="activity-item">
                    <Avatar name={entry.actorName} color={entry.avatarColor} image={entry.avatarDataUrl} size="sm" />
                    <div className="activity-copy">
                      <p><strong>{entry.actorName}</strong> {entry.summary}</p>
                      <span>{entry.detail} · {formatRelative(entry.at)}</span>
                    </div>
                  </li>
                ))}
              </ol>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}
