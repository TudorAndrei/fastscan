// Sync providers that this build enables (spec section 13.4). They are build-time settings,
// because the Content Security Policy is fixed at build time.

import { parseWebdavOrigins } from "../lib/csp";
import { dropboxProvider, googleProvider, type OAuthProvider, type OAuthProviderId } from "./oauth";

export type ProviderId = "webdav" | OAuthProviderId;

function value(text: string | undefined): string | undefined {
  const trimmed = text?.trim();
  return trimmed ? trimmed : undefined;
}

const googleClientId = value(import.meta.env.VITE_GOOGLE_CLIENT_ID);
const dropboxClientId = value(import.meta.env.VITE_DROPBOX_CLIENT_ID);

export const syncConfig = {
  webdavOrigins: parseWebdavOrigins(import.meta.env.VITE_WEBDAV_ORIGINS),
  oauth: {
    ...(googleClientId ? { google: googleProvider(googleClientId) } : {}),
    ...(dropboxClientId ? { dropbox: dropboxProvider(dropboxClientId) } : {}),
  } as Partial<Record<OAuthProviderId, OAuthProvider>>,
};

export function availableProviders(): ProviderId[] {
  const providers: ProviderId[] = [];
  if (syncConfig.webdavOrigins.length > 0) providers.push("webdav");
  if (syncConfig.oauth.google) providers.push("google");
  if (syncConfig.oauth.dropbox) providers.push("dropbox");
  return providers;
}

export const PROVIDER_NAMES: Record<ProviderId, string> = {
  webdav: "WebDAV (Nextcloud)",
  google: "Google Drive",
  dropbox: "Dropbox",
};
