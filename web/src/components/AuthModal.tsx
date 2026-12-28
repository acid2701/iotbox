import React, { useEffect } from 'react';
import { AuthMeResponse } from '../types';
import { CloseIcon, LockIcon, LogOutIcon, ShieldIcon, UserIcon } from './Icons';

interface AuthModalProps {
  open: boolean;
  auth: AuthMeResponse | null;
  busy: boolean;
  error: string | null;
  onClose: () => void;
  onClaimGuest: () => void;
  onLogout: () => void;
  onOpenAdmin: () => void;
}

export const AuthModal: React.FC<AuthModalProps> = ({
  open,
  auth,
  busy,
  error,
  onClose,
  onClaimGuest,
  onLogout,
  onOpenAdmin,
}) => {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const user = auth?.user ?? null;
  const googleReady = auth?.oauthProviders.google ?? false;
  const githubReady = auth?.oauthProviders.github ?? false;
  const returnTo = encodeURIComponent(window.location.pathname || '/');

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="modal-auth-title"
      onClick={onClose}
    >
      <div className="modal-card modal-card-narrow" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <h2 id="modal-auth-title">{user ? 'Akun Aktif' : 'Masuk ke Simulator IoT'}</h2>
            <p className="modal-sub">
              {user
                ? 'Proyek akun tersinkron ke server dan mendukung mode privat, link, atau publik.'
                : 'Tanpa login pun proyek Anda tetap aman dan terpisah per perangkat/browser.'}
            </p>
          </div>
          <button
            type="button"
            className="mini-btn icon-btn"
            onClick={onClose}
            aria-label="Tutup jendela akun"
          >
            <CloseIcon size={15} />
          </button>
        </div>

        {error && (
          <div className="status-banner is-error" role="alert">
            <span>{error}</span>
          </div>
        )}

        {user ? (
          <div className="auth-profile-box">
            <div className="auth-user-row">
              {user.avatarUrl ? (
                <img
                  src={user.avatarUrl}
                  alt={user.name}
                  className="auth-avatar"
                  width={40}
                  height={40}
                  referrerPolicy="no-referrer"
                />
              ) : (
                <div className="auth-avatar auth-avatar-fallback" aria-hidden="true">
                  {user.name.slice(0, 1).toUpperCase()}
                </div>
              )}
              <div className="auth-user-meta">
                <span className="auth-user-name">{user.name}</span>
                <span className="auth-user-email">{user.email}</span>
              </div>
              <span className={`role-tag ${user.role === 'superadmin' ? 'is-admin' : ''}`}>
                {user.role === 'superadmin' ? 'Superadmin' : 'Pengguna'}
              </span>
            </div>

            {auth && auth.guestProjectCount > 0 && (
              <div className="guest-claim-card">
                <p className="guest-claim-text">
                  Ada <strong>{auth.guestProjectCount} proyek tamu</strong> yang disimpan dari browser ini. Pindahkan ke akun Anda agar mudah dibuka di perangkat lain.
                </p>
                <button
                  type="button"
                  className="btn-secondary"
                  disabled={busy}
                  onClick={onClaimGuest}
                >
                  <LockIcon size={14} />
                  <span>{busy ? 'Memindahkan...' : 'Klaim Proyek Perangkat Ini'}</span>
                </button>
              </div>
            )}

            <div className="modal-actions">
              {user.role === 'superadmin' && (
                <button
                  type="button"
                  className="btn-primary"
                  onClick={() => {
                    onClose();
                    onOpenAdmin();
                  }}
                >
                  <ShieldIcon size={15} />
                  <span>Panel Admin</span>
                </button>
              )}
              <button type="button" className="btn-secondary" disabled={busy} onClick={onLogout}>
                <LogOutIcon size={14} />
                <span>Keluar</span>
              </button>
            </div>
          </div>
        ) : (
          <div className="auth-login-box">
            {googleReady || githubReady ? (
              <div className="auth-provider-list">
                {googleReady && (
                  <a
                    className="btn-secondary auth-provider-btn"
                    href={`/api/v1/auth/oauth/google/start?return_to=${returnTo}`}
                  >
                    <UserIcon size={15} />
                    <span>Lanjutkan dengan Google</span>
                  </a>
                )}
                {githubReady && (
                  <a
                    className="btn-secondary auth-provider-btn"
                    href={`/api/v1/auth/oauth/github/start?return_to=${returnTo}`}
                  >
                    <UserIcon size={15} />
                    <span>Lanjutkan dengan GitHub</span>
                  </a>
                )}
              </div>
            ) : (
              <div className="status-banner" role="status">
                <span>
                  Login Google/GitHub belum diaktifkan oleh admin. Anda tetap bisa merangkai, simulasi, dan menyimpan proyek terisolasi per perangkat ini.
                </span>
              </div>
            )}

            <p className="auth-note">
              <strong>Isolasi perangkat tamu:</strong> Browser tidak mengizinkan situs membaca alamat MAC perangkat demi privasi. Server memisahkan proyek tamu memakai cookie perangkat acak <code>HttpOnly</code>, sehingga komputer atau browser berbeda pada Wi-Fi yang sama tetap memiliki daftar proyek terpisah.
            </p>
          </div>
        )}
      </div>
    </div>
  );
};
