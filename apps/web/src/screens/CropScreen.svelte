<script lang="ts">
  import PageEditor from "../components/PageEditor.svelte";
  import { documentStore } from "../storage";
  import { router } from "../lib/router.svelte";
  import { defaultTitle } from "../lib/format";
  import { recognizeLater } from "../ocr";
  import type { PageUpdate } from "../lib/types";

  interface Props {
    documentId: string | null;
    photo: Blob;
    returnTo: "camera" | "document";
    captureMode: "outline" | "full" | "manual" | null;
  }

  let { documentId, photo, returnTo, captureMode }: Props = $props();

  async function save(page: PageUpdate, right?: PageUpdate): Promise<void> {
    const first = { original: photo, ...page };
    const saved = await documentStore.addPages(
      documentId ? { documentId } : { title: defaultTitle() },
      right ? [first, { original: photo, ...right }] : [first],
    );
    for (const record of saved) recognizeLater(record);
    const docId = saved[0]!.documentId;
    if (returnTo === "camera") router.navigate({ name: "camera", documentId: docId, resumeCapture: captureMode !== null });
    else router.navigate({ name: "document", documentId: docId });
  }

  function cancel(): void {
    if (returnTo === "camera") router.navigate({ name: "camera", documentId });
    else if (documentId) router.navigate({ name: "document", documentId });
    else router.navigate({ name: "library" });
  }
</script>

<PageEditor {photo} initial={null} fullFrame={captureMode === "full"} title="Crop page" onSave={save} onCancel={cancel} />
