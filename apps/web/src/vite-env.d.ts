/// <reference types="svelte" />
/// <reference types="vite/client" />

interface ImportMetaEnv {
  /**
   * Test builds only: plain-HTTP local origins (the fake WebDAV server) that the CSP and the
   * sync settings also accept. Production builds leave it unset.
   */
  readonly VITE_SYNC_TEST_ORIGINS?: string;
}
