// SPDX-License-Identifier: GPL-3.0-or-later
export default function Logo({ tamanho = 32 }: { tamanho?: number }) {
  return (
    <svg width={tamanho} height={tamanho} viewBox="0 0 64 64" aria-hidden="true">
      <defs>
        <linearGradient id="logo-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#3b6cf6" />
          <stop offset="1" stopColor="#1f3fb8" />
        </linearGradient>
      </defs>
      <rect x="4" y="4" width="56" height="56" rx="14" fill="url(#logo-g)" />
      <path d="M22 14h15l9 9v25a3 3 0 0 1-3 3H22a3 3 0 0 1-3-3V17a3 3 0 0 1 3-3z" fill="#fff" />
      <path d="M37 14v7a2 2 0 0 0 2 2h7" fill="#c9d6ff" />
      <rect x="24" y="30" width="16" height="2.6" rx="1.3" fill="#3b6cf6" />
      <rect x="24" y="36" width="16" height="2.6" rx="1.3" fill="#9db3f9" />
      <rect x="24" y="42" width="10" height="2.6" rx="1.3" fill="#9db3f9" />
    </svg>
  );
}
