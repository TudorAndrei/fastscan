/// <reference types="svelte" />
/// <reference types="vite/client" />

declare const __UVDOC_HASH__: string | null;

interface ImportMetaEnv {
  /**
   * Test builds only: plain-HTTP local origins (the fake WebDAV server) that the CSP and the
   * sync settings also accept. Production builds leave it unset.
   */
  readonly VITE_SYNC_TEST_ORIGINS?: string;
}
