import React, { useCallback, useEffect, useState } from 'react';
import {
  fetchAdminAuditLogs,
  fetchAdminOverview,
  fetchAdminSettings,
  fetchAdminUsers,
  saveAdminSettings,
  updateAdminUser,
} from '../api';
import {
  AdminOverview,
  AdminSettingItem,
  AdminUserItem,
  AuditLogItem,
  AuthMeResponse,
  ThemeMode,
} from '../types';
import {
  BrandCircuitIcon,
  CheckIcon,
  CloseIcon,
  CopyIcon,
  MoonIcon,
  SearchIcon,
  ShieldIcon,
  SunIcon,
  UserIcon,
} from './Icons';

interface AdminPageProps {
  theme: ThemeMode;
  onToggleTheme: () => void;
  auth: AuthMeResponse | null;
  authError?: string | null;
  onClearAuthError?: () => void;
  onBack: () => void;
  onAuthChanged: () => void;
}

type AdminTab = 'overview' | 'users' | 'settings' | 'audit';

export const AdminPage: React.FC<AdminPageProps> = ({
  theme,
  onToggleTheme,
  auth,
  authError,
  onClearAuthError,
  onBack,
  onAuthChanged,
}) => {
  const [tab, setTab] = useState<AdminTab>('overview');
  const [overview, setOverview] = useState<AdminOverview | null>(null);
  const [users, setUsers] = useState<AdminUserItem[]>([]);
  const [userQuery, setUserQuery] = useState('');
  const [settings, setSettings] = useState<AdminSettingItem[]>([]);
  const [masterKeyOk, setMasterKeyOk] = useState(true);
  const [draftValues, setDraftValues] = useState<Record<string, string>>({});
  const [clearKeys, setClearKeys] = useState<string[]>([]);
  const [auditLogs, setAuditLogs] = useState<AuditLogItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [copiedUri, setCopiedUri] = useState<string | null>(null);

  const isAdmin = auth?.user?.role === 'superadmin';

  const loadData = useCallback(async (targetTab: AdminTab, q = '') => {
    setLoading(true);
    setError(null);
    try {
      if (targetTab === 'overview') {
        const ov = await fetchAdminOverview();
        setOverview(ov);
        setMasterKeyOk(ov.masterKeyConfigured);
      } else if (targetTab === 'users') {
        setUsers(await fetchAdminUsers(q));
      } else if (targetTab === 'settings') {
        const res = await fetchAdminSettings();
        setSettings(res.items);
        setMasterKeyOk(res.masterKeyConfigured);
        const initDraft: Record<string, string> = {};
        for (const item of res.items) {
          initDraft[item.key] = item.isSecret ? '' : (item.value ?? '');
        }
        setDraftValues(initDraft);
        setClearKeys([]);
      } else {
        setAuditLogs(await fetchAdminAuditLogs(100));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Gagal memuat data admin.');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!isAdmin) {
      setLoading(false);
      return;
    }
    void loadData(tab, userQuery);
  }, [isAdmin, tab, loadData]);

  async function handleSaveSettings(e: React.FormEvent) {
    e.preventDefault();
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const payload: Record<string, string> = {};
      for (const item of settings) {
        if (clearKeys.includes(item.key)) continue;
        const val = draftValues[item.key] ?? '';
        if (item.isSecret && val.trim() === '') continue;
        payload[item.key] = val;
      }
      const res = await saveAdminSettings(payload, clearKeys);
      setSettings(res.items);
      setMasterKeyOk(res.masterKeyConfigured);
      const nextDraft: Record<string, string> = {};
      for (const item of res.items) {
        nextDraft[item.key] = item.isSecret ? '' : (item.value ?? '');
      }
      setDraftValues(nextDraft);
      setClearKeys([]);
      setNotice('Pengaturan tersimpan dan langsung aktif.');
      onAuthChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal menyimpan pengaturan.');
    } finally {
      setSaving(false);
    }
  }

  async function handleUserUpdate(
    user: AdminUserItem,
    patch: { role?: 'user' | 'superadmin'; disabled?: boolean },
  ) {
    setError(null);
    setNotice(null);
    try {
      await updateAdminUser(user.id, patch);
      setNotice(`Akun ${user.email} diperbarui.`);
      await loadData('users', userQuery);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal memperbarui pengguna.');
    }
  }

  const returnTo = encodeURIComponent('/admin');
  const origin = typeof window !== 'undefined' ? window.location.origin : 'https://iot.hellocids.my.id';
  const callbackUrls = [
    { label: 'Google Callback URL', url: `${origin}/api/v1/auth/oauth/google/callback` },
    { label: 'GitHub Callback URL', url: `${origin}/api/v1/auth/oauth/github/callback` },
  ];

  async function handleCopyUri(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      setCopiedUri(url);
      window.setTimeout(() => setCopiedUri((prev) => (prev === url ? null : prev)), 1800);
    } catch {
      setError('Gagal menyalin URL callback ke clipboard.');
    }
  }

  return (
    <div className="admin-shell">
      <header className="topbar admin-topbar">
        <div className="topbar-left">
          <button type="button" className="btn-secondary" onClick={onBack}>
            <span>Kembali ke Lab</span>
          </button>
          <span className="brand-mark">
            <ShieldIcon size={17} className="brand-icon" />
            <span>Panel Superadmin</span>
          </span>
        </div>
        <div className="topbar-actions">
          <button
            type="button"
            className="btn-secondary icon-btn"
            aria-label={theme === 'dark' ? 'Ubah ke mode terang' : 'Ubah ke mode gelap'}
            onClick={onToggleTheme}
          >
            {theme === 'dark' ? <SunIcon size={15} /> : <MoonIcon size={15} />}
          </button>
        </div>
      </header>

      <main className="admin-main">
        {!auth?.user ? (
          <section className="admin-guard-card">
            <BrandCircuitIcon size={28} className="brand-icon" />
            <h1>Akses Superadmin Terbatas</h1>
            <p>Masuk dengan akun superadmin yang terdaftar untuk mengelola pengguna, OAuth, rate limit, dan audit log.</p>
            {authError && (
              <div className="status-banner is-error admin-auth-error" role="alert">
                <span>{authError}</span>
                {onClearAuthError && (
                  <button
                    type="button"
                    className="mini-btn icon-btn"
                    aria-label="Tutup pesan error login"
                    onClick={onClearAuthError}
                  >
                    <CloseIcon size={13} />
                  </button>
                )}
              </div>
            )}
            <div className="auth-provider-list">
              {auth?.oauthProviders.google && (
                <a className="btn-primary auth-provider-btn" href={`/api/v1/auth/oauth/google/start?return_to=${returnTo}`}>
                  <UserIcon size={15} />
                  <span>Masuk dengan Google</span>
                </a>
              )}
              {auth?.oauthProviders.github && (
                <a className="btn-secondary auth-provider-btn" href={`/api/v1/auth/oauth/github/start?return_to=${returnTo}`}>
                  <UserIcon size={15} />
                  <span>Masuk dengan GitHub</span>
                </a>
              )}
              {!auth?.oauthProviders.google && !auth?.oauthProviders.github && (
                <div className="status-banner" role="status">
                  <span>Belum ada provider OAuth aktif di server. Konfigurasi awal dilakukan oleh operator VPS pada database &amp; environment <code>SETTINGS_MASTER_KEY</code> + <code>SUPERADMIN_EMAILS</code>.</span>
                </div>
              )}
            </div>
          </section>
        ) : !isAdmin ? (
          <section className="admin-guard-card">
            <ShieldIcon size={28} className="brand-icon" />
            <h1>Bukan Akun Superadmin</h1>
            <p>Akun <strong>{auth.user.email}</strong> tidak memiliki izin membuka halaman ini.</p>
            <button type="button" className="btn-primary" onClick={onBack}>
              <span>Kembali ke Simulator</span>
            </button>
          </section>
        ) : (
          <div className="admin-container">
            {!masterKeyOk && (
              <div className="status-banner is-error" role="alert">
                <span>
                  <code>SETTINGS_MASTER_KEY</code> belum aktif di server. Atur kunci 32 byte di environment systemd agar rahasia OAuth tetap bisa didekripsi setelah restart.
                </span>
              </div>
            )}

            {(authError || error) && (
              <div className="status-banner is-error admin-auth-error" role="alert">
                <span>{error ?? authError}</span>
                {!error && authError && onClearAuthError && (
                  <button
                    type="button"
                    className="mini-btn icon-btn"
                    aria-label="Tutup pesan error login"
                    onClick={onClearAuthError}
                  >
                    <CloseIcon size={13} />
                  </button>
                )}
              </div>
            )}
            {notice && (
              <div className="status-banner is-ok" role="status">
                <CheckIcon size={15} />
                <span>{notice}</span>
              </div>
            )}

            <nav className="admin-tabs" aria-label="Menu Admin">
              {(
                [
                  ['overview', 'Ringkasan'],
                  ['users', 'Pengguna & Role'],
                  ['settings', 'OAuth & Pengaturan'],
                  ['audit', 'Audit Log'],
                ] as Array<[AdminTab, string]>
              ).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  className={`admin-tab ${tab === id ? 'is-active' : ''}`}
                  onClick={() => {
                    setNotice(null);
                    setTab(id);
                  }}
                >
                  {label}
                </button>
              ))}
            </nav>

            {loading ? (
              <div className="admin-empty">Memuat data...</div>
            ) : tab === 'overview' && overview ? (
              <section className="admin-section">
                <div className="admin-stat-grid">
                  <div className="admin-stat-card">
                    <span className="admin-stat-label">Total Pengguna</span>
                    <strong className="admin-stat-val mono-num">{overview.totalUsers}</strong>
                  </div>
                  <div className="admin-stat-card">
                    <span className="admin-stat-label">Sesi Aktif</span>
                    <strong className="admin-stat-val mono-num">{overview.activeSessions}</strong>
                  </div>
                  <div className="admin-stat-card">
                    <span className="admin-stat-label">Total Proyek Cloud</span>
                    <strong className="admin-stat-val mono-num">{overview.totalProjects}</strong>
                  </div>
                  <div className="admin-stat-card">
                    <span className="admin-stat-label">Proyek Tamu (Perangkat)</span>
                    <strong className="admin-stat-val mono-num">{overview.guestProjects}</strong>
                  </div>
                  <div className="admin-stat-card">
                    <span className="admin-stat-label">Total Tayangan</span>
                    <strong className="admin-stat-val mono-num">{overview.totalViews}</strong>
                  </div>
                  <div className="admin-stat-card">
                    <span className="admin-stat-label">Entri Audit Log</span>
                    <strong className="admin-stat-val mono-num">{overview.totalAuditLogs}</strong>
                  </div>
                </div>

                <div className="admin-panel-card">
                  <h2>Distribusi Visibilitas &amp; Kesiapan OAuth</h2>
                  <div className="admin-kv-list">
                    <div><span>Proyek Privat</span><strong className="mono-num">{overview.privateProjects}</strong></div>
                    <div><span>Proyek Tak Terdaftar (Link)</span><strong className="mono-num">{overview.unlistedProjects}</strong></div>
                    <div><span>Proyek Publik</span><strong className="mono-num">{overview.publicProjects}</strong></div>
                    <div><span>Google OAuth</span><strong>{overview.oauthGoogleReady ? 'Aktif & Lengkap' : 'Belum Aktif'}</strong></div>
                    <div><span>GitHub OAuth</span><strong>{overview.oauthGithubReady ? 'Aktif & Lengkap' : 'Belum Aktif'}</strong></div>
                    <div><span>Kunci Enkripsi Master (AES-256-GCM)</span><strong>{overview.masterKeyConfigured ? 'Terpasang' : 'Sementara (Perlu env)'}</strong></div>
                  </div>
                </div>
              </section>
            ) : tab === 'users' ? (
              <section className="admin-section">
                <form
                  className="admin-search-row"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void loadData('users', userQuery);
                  }}
                >
                  <div className="search-wrap admin-search-wrap">
                    <SearchIcon size={14} className="search-icon" />
                    <input
                      type="search"
                      className="text-input search-input"
                      placeholder="Cari email atau nama..."
                      aria-label="Cari pengguna"
                      value={userQuery}
                      onChange={(e) => setUserQuery(e.target.value)}
                    />
                  </div>
                  <button type="submit" className="btn-secondary">
                    <span>Cari</span>
                  </button>
                </form>

                {users.length === 0 ? (
                  <div className="admin-empty">Belum ada pengguna terdaftar.</div>
                ) : (
                  <div className="admin-table-wrap">
                    <table className="admin-table">
                      <thead>
                        <tr>
                          <th>Pengguna</th>
                          <th>Provider</th>
                          <th>Proyek</th>
                          <th>Role</th>
                          <th>Status</th>
                          <th>Aksi</th>
                        </tr>
                      </thead>
                      <tbody>
                        {users.map((u) => (
                          <tr key={u.id}>
                            <td>
                              <div className="admin-user-cell">
                                <strong>{u.name}</strong>
                                <span className="admin-muted">{u.email}</span>
                              </div>
                            </td>
                            <td>{u.provider}</td>
                            <td className="mono-num">{u.projectCount}</td>
                            <td>
                              <span className={`role-tag ${u.role === 'superadmin' ? 'is-admin' : ''}`}>
                                {u.role}
                              </span>
                            </td>
                            <td>{u.disabled ? 'Nonaktif' : 'Aktif'}</td>
                            <td>
                              <div className="admin-row-actions">
                                <button
                                  type="button"
                                  className="mini-btn"
                                  onClick={() =>
                                    void handleUserUpdate(u, {
                                      role: u.role === 'superadmin' ? 'user' : 'superadmin',
                                    })
                                  }
                                >
                                  {u.role === 'superadmin' ? 'Jadikan User' : 'Jadikan Admin'}
                                </button>
                                <button
                                  type="button"
                                  className={`mini-btn ${u.disabled ? '' : 'is-danger'}`}
                                  onClick={() => void handleUserUpdate(u, { disabled: !u.disabled })}
                                >
                                  {u.disabled ? 'Aktifkan' : 'Nonaktifkan'}
                                </button>
                              </div>
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </section>
            ) : tab === 'settings' ? (
              <form className="admin-section" onSubmit={handleSaveSettings}>
                <div className="admin-panel-card">
                  <h2>OAuth Dinamis, Feature Flags &amp; Batas Rate Limit</h2>
                  <p className="modal-sub">
                    Rahasia Client Secret disimpan terenkripsi <strong>AES-256-GCM</strong> di SQLite. Nilai rahasia yang sudah tersimpan disamarkan dan tidak pernah dikirim ulang ke browser.
                  </p>

                  <div className="admin-callback-box">
                    <span className="field-label">URL Callback (Authorization Redirect URI)</span>
                    {callbackUrls.map((cb) => (
                      <div key={cb.url} className="admin-callback-row">
                        <div className="admin-callback-meta">
                          <span className="admin-muted">{cb.label}</span>
                          <code className="admin-code admin-callback-uri">{cb.url}</code>
                        </div>
                        <button
                          type="button"
                          className="mini-btn"
                          onClick={() => void handleCopyUri(cb.url)}
                        >
                          {copiedUri === cb.url ? <CheckIcon size={13} /> : <CopyIcon size={13} />}
                          <span>{copiedUri === cb.url ? 'Tersalin' : 'Salin'}</span>
                        </button>
                      </div>
                    ))}
                  </div>

                  <div className="admin-form-grid">
                    {settings.map((item) => {
                      const isBool = item.key.endsWith('_enabled');
                      const isNum = item.key.startsWith('rate_');
                      const isCleared = clearKeys.includes(item.key);
                      const val = draftValues[item.key] ?? '';

                      if (isBool) {
                        const checked = val === 'true' || val === '1';
                        return (
                          <label key={item.key} className="admin-check-row">
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={(e) =>
                                setDraftValues((prev) => ({
                                  ...prev,
                                  [item.key]: e.target.checked ? 'true' : 'false',
                                }))
                              }
                            />
                            <span>{item.label}</span>
                          </label>
                        );
                      }

                      return (
                        <div key={item.key} className="admin-field">
                          <label htmlFor={`set-${item.key}`} className="field-label">
                            {item.label}
                            {item.isSecret && item.hasValue && !isCleared && (
                              <span className="admin-muted"> (tersimpan: {item.masked})</span>
                            )}
                          </label>
                          <div className="admin-field-row">
                            <input
                              id={`set-${item.key}`}
                              type={item.isSecret ? 'password' : isNum ? 'number' : 'text'}
                              className="text-input"
                              disabled={isCleared}
                              autoComplete="off"
                              placeholder={
                                item.isSecret
                                  ? item.hasValue
                                    ? 'Kosongkan agar tidak mengubah nilai lama'
                                    : 'Tempel secret baru'
                                  : ''
                              }
                              value={val}
                              onChange={(e) =>
                                setDraftValues((prev) => ({ ...prev, [item.key]: e.target.value }))
                              }
                            />
                            {item.isSecret && item.hasValue && (
                              <button
                                type="button"
                                className={`mini-btn ${isCleared ? '' : 'is-danger'}`}
                                onClick={() =>
                                  setClearKeys((prev) =>
                                    prev.includes(item.key)
                                      ? prev.filter((k) => k !== item.key)
                                      : [...prev, item.key],
                                  )
                                }
                              >
                                {isCleared ? 'Batal Hapus' : 'Hapus'}
                              </button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  <div className="modal-actions">
                    <button type="submit" className="btn-primary" disabled={saving}>
                      <span>{saving ? 'Menyimpan...' : 'Simpan Pengaturan'}</span>
                    </button>
                  </div>
                </div>
              </form>
            ) : (
              <section className="admin-section">
                {auditLogs.length === 0 ? (
                  <div className="admin-empty">Belum ada catatan aktivitas.</div>
                ) : (
                  <div className="admin-table-wrap">
                    <table className="admin-table">
                      <thead>
                        <tr>
                          <th>Waktu (UTC)</th>
                          <th>Aktor</th>
                          <th>Aksi</th>
                          <th>Target / Detail</th>
                          <th>IP</th>
                        </tr>
                      </thead>
                      <tbody>
                        {auditLogs.map((log) => (
                          <tr key={log.id}>
                            <td className="mono-num admin-nowrap">{log.createdAt.replace('T', ' ').slice(0, 19)}</td>
                            <td>{log.actorEmail ?? log.actorId ?? 'sistem'}</td>
                            <td><code className="admin-code">{log.action}</code></td>
                            <td className="admin-detail-cell">
                              {log.target ?? ''}{log.detail ? ` ${log.detail}` : ''}
                            </td>
                            <td className="mono-num admin-nowrap">{log.ip ?? '-'}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </section>
            )}
          </div>
        )}
      </main>
    </div>
  );
};
