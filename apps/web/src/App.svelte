<script lang="ts">
  import { onMount } from "svelte";
  import { registerSW } from "virtual:pwa-register";
  import Toast from "./components/Toast.svelte";
  import { router, type Route } from "./lib/router.svelte";
  import { scanner } from "./scanner/client";
  import CameraScreen from "./screens/CameraScreen.svelte";
  import CropScreen from "./screens/CropScreen.svelte";
  import DocumentScreen from "./screens/DocumentScreen.svelte";
  import EditPageScreen from "./screens/EditPageScreen.svelte";
  import LibraryScreen from "./screens/LibraryScreen.svelte";
  import SettingsScreen from "./screens/SettingsScreen.svelte";
  import { healthMessage } from "./lib/format";
  import { documentStore } from "./storage";
  import { sync } from "./sync/controller.svelte";

  /** The offline notice is information only, so it closes itself and never blocks controls for long. */
  const OFFLINE_TOAST_MS = 4000;
  let offlineReady = $state(false);
  let needRefresh = $state(false);
  /** Set when the browser deleted stored data (spec section 13.2). */
  let storageProblem = $state<string | null>(null);
  let updateSW: ((reloadPage?: boolean) => Promise<void>) | null = null;

  const HISTORY_MARK = "fastscan";

  function isMarked(): boolean {
    const state: unknown = history.state;
    return typeof state === "object" && state !== null && HISTORY_MARK in state;
  }

  /** Where the system back button goes from each screen. */
  function parentOf(route: Route): Route {
    switch (route.name) {
      case "library":
      case "document":
      case "settings":
        return { name: "library" };
      case "camera":
      case "crop":
        return route.documentId ? { name: "document", documentId: route.documentId } : { name: "library" };
      case "editPage":
        return { name: "document", documentId: route.documentId };
    }
  }

  // One history entry stands for "inside the app"; the back button pops it.
  $effect(() => {
    const name = router.route.name;
    if (name !== "library" && !isMarked()) {
      history.pushState({ [HISTORY_MARK]: true }, "");
    } else if (name === "library" && isMarked()) {
      history.back();
    }
  });

  onMount(() => {
    const onPopState = () => {
      if (router.route.name !== "library") router.navigate(parentOf(router.route));
    };
    window.addEventListener("popstate", onPopState);

    // Eviction check first: when the metadata is gone, the files stay until the user decides.
    documentStore
      .checkHealth()
      .then(async (health) => {
        storageProblem = healthMessage(health);
        if (health.state !== "metadataMissing") await documentStore.cleanupOrphans();
      })
      .catch((error: unknown) => {
        console.warn("Storage check failed", error);
      });

    // Sync starts only after the user connected a provider (spec section 13.4).
    sync
      .init()
      .then((returned) => {
        if (returned) router.navigate({ name: "settings" });
      })
      .catch((error: unknown) => {
        console.warn("Sync start failed", error);
      });

    // Warm the WASM worker so the first scan starts quickly.
    Promise.resolve()
      .then(() => scanner().init())
      .catch((error: unknown) => {
        console.warn("Scanner warm-up failed", error);
      });

    try {
      updateSW = registerSW({
        onOfflineReady() {
          offlineReady = true;
        },
        onNeedRefresh() {
          needRefresh = true;
        },
        onRegisterError(error: unknown) {
          console.warn("Service worker registration failed", error);
        },
      });
    } catch (error) {
      console.warn("Service worker registration failed", error);
    }

    return () => window.removeEventListener("popstate", onPopState);
  });

  function reload(): void {
    needRefresh = false;
    if (updateSW) {
      updateSW(true).catch(() => location.reload());
    } else {
      location.reload();
    }
  }
</script>

{#snippet screen(route: Route)}
  {#if route.name === "library"}
    <LibraryScreen />
  {:else if route.name === "document"}
    {#key route.documentId}
      <DocumentScreen documentId={route.documentId} pageId={route.pageId} />
    {/key}
  {:else if route.name === "settings"}
    <SettingsScreen />
  {:else if route.name === "camera"}
    <CameraScreen documentId={route.documentId} resumeCapture={route.resumeCapture ?? false} />
  {:else if route.name === "crop"}
    <CropScreen documentId={route.documentId} photo={route.photo} returnTo={route.returnTo} captureMode={route.captureMode ?? null} />
  {:else if route.name === "editPage"}
    <EditPageScreen documentId={route.documentId} pageId={route.pageId} />
  {:else}
    {@const unreachable: never = route}
    {unreachable}
  {/if}
{/snippet}

{@render screen(router.route)}

<div class="toasts" aria-live="polite">
  {#if storageProblem}
    <Toast
      message={storageProblem}
      actionLabel="Open settings"
      onAction={() => {
        storageProblem = null;
        router.navigate({ name: "settings" });
      }}
      onDismiss={() => (storageProblem = null)}
    />
  {:else if needRefresh}
    <Toast
      message="New version available"
      actionLabel="Reload"
      onAction={reload}
      onDismiss={() => (needRefresh = false)}
    />
  {:else if offlineReady}
    <Toast
      message="App ready to work offline"
      timeoutMs={OFFLINE_TOAST_MS}
      onDismiss={() => (offlineReady = false)}
    />
  {/if}
</div>

<style>
  .toasts {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 100;
    display: flex;
    justify-content: center;
    padding: 0 calc(var(--space-4) + env(safe-area-inset-right))
      calc(88px + env(safe-area-inset-bottom)) calc(var(--space-4) + env(safe-area-inset-left));
    pointer-events: none;
  }
</style>
