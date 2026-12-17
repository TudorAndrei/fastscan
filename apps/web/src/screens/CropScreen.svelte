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
  }

  let { documentId, photo, returnTo }: Props = $props();

  async function save(page: PageUpdate): Promise<void> {
    const docId = documentId ?? (await documentStore.createDocument(defaultTitle())).id;
    recognizeLater(await documentStore.addPage(docId, { original: photo, ...page }));
    if (returnTo === "camera") router.navigate({ name: "camera", documentId: docId });
    else router.navigate({ name: "document", documentId: docId });
  }

  function cancel(): void {
    if (returnTo === "camera") router.navigate({ name: "camera", documentId });
    else if (documentId) router.navigate({ name: "document", documentId });
    else router.navigate({ name: "library" });
  }
</script>

<PageEditor {photo} initial={null} title="Crop page" onSave={save} onCancel={cancel} />
