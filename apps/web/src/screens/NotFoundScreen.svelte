<script lang="ts">
  import TopBar from "../components/TopBar.svelte";

  const home = import.meta.env.BASE_URL;
</script>

<div class="screen">
  <TopBar title="fastscan" />

  <main>
    <section class="panel" aria-labelledby="not-found-heading">
      <h2 id="not-found-heading">Page not found</h2>
      <p>This page does not exist. fastscan is a single-page offline document scanner.</p>
      <a class="btn btn-primary" href={home}>Open fastscan</a>
    </section>
  </main>
</div>

<style>
  .screen {
    min-height: 100dvh;
    display: flex;
    flex-direction: column;
  }

  main {
    flex: 1;
    display: grid;
    place-items: center;
    padding: var(--space-5) calc(var(--space-4) + env(safe-area-inset-right)) var(--space-5)
      calc(var(--space-4) + env(safe-area-inset-left));
  }

  .panel {
    width: 100%;
    max-width: 440px;
    padding: var(--space-5);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface);
    box-shadow: var(--shadow);
  }

  h2 {
    margin: 0 0 var(--space-2);
    font-size: 1.25rem;
  }

  p {
    margin: 0 0 var(--space-4);
    color: var(--text-muted);
    line-height: 1.5;
  }
</style>
