/// <reference types="svelte" />
/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** OAuth client id of the Google Drive sync app; unset hides Google Drive (spec 13.4). */
  readonly VITE_GOOGLE_CLIENT_ID?: string;
  /** App key of the Dropbox sync app; unset hides Dropbox. */
  readonly VITE_DROPBOX_CLIENT_ID?: string;
  /** WebDAV server origins that the CSP allows, or "https:"; unset hides WebDAV. */
  readonly VITE_WEBDAV_ORIGINS?: string;
}
