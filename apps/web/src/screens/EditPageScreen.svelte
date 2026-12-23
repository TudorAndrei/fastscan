<script lang="ts">
  import PageEditor, { type EditorInitial } from "../components/PageEditor.svelte";
  import { documentStore } from "../storage";
  import { errorMessage } from "../lib/error";
  import { router } from "../lib/router.svelte";
  import { recognizeLater } from "../ocr";
  import type { PageUpdate } from "../lib/types";

  interface Props {
    documentId: string;
    pageId: string;
  }

  let { documentId, pageId }: Props = $props();

  let photo = $state<Blob | null>(null);
  let initial = $state<EditorInitial | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    const docId = documentId;
    const id = pageId;
    let cancelled = false;
    photo = null;
    initial = null;
    error = null;

    void (async () => {
      try {
        const pages = await documentStore.getPages(docId);
        const page = pages.find((p) => p.id === id);
        if (!page) throw new Error("The page no longer exists.");
        const blob = await documentStore.readBlob(page.originalImagePath);
        if (cancelled) return;
        initial = {
          corners: page.corners,
          rotation: page.rotation,
          enhancement: page.enhancement,
          ...(page.aspect ? { aspect: page.aspect } : {}),
          ...(page.dewarp ? { dewarp: page.dewarp } : {}),
        };
        photo = blob;
      } catch (e) {
        if (!cancelled) error = `Could not open the page. ${errorMessage(e)}`;
      }
    })();

    return () => {
      cancelled = true;
    };
  });

  async function save(update: PageUpdate): Promise<void> {
    recognizeLater(await documentStore.updatePage(pageId, update));
    router.navigate({ name: "document", documentId });
  }

  function back(): void {
    router.navigate({ name: "document", documentId });
  }
</script>

{#if photo && initial}
  <PageEditor {photo} {initial} title="Edit page" onSave={save} onCancel={back} />
{:else}
  <section class="screen">
    {#if error}
      <p role="alert">{error}</p>
      <button type="button" onclick={back}>Back to document</button>
    {:else}
      <p role="status">Loading page…</p>
    {/if}
  </section>
{/if}

<style>
  .screen {
    position: fixed;
    inset: 0;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--space-4);
    padding: env(safe-area-inset-top) var(--space-4) env(safe-area-inset-bottom);
    background: var(--camera-bg);
    color: var(--camera-text);
    text-align: center;
  }

  p[role="alert"] {
    color: var(--danger);
  }

  button {
    min-height: var(--tap);
    padding: 0 var(--space-4);
    border: 0;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--accent-text);
    cursor: pointer;
  }

  button:focus-visible {
    outline: 2px solid var(--camera-text);
    outline-offset: 2px;
  }
</style>
