<script lang="ts">
  import { goto } from "$app/navigation";
  import { onDestroy, onMount } from "svelte";
  import { page } from "$app/stores";
  import { get } from "svelte/store";
  import { convertFileSrc, invoke } from "@tauri-apps/api/core";

  type ImagePair = {
    preview: string;
    raw: string;
  };

  type ImageItem = {
    path: ImagePair;
    error?: boolean;
  };

  type AnimationDirection = "forward" | "backward";
  type AnimationPhase = "none" | "out" | "in";

  const PREVIEW_CACHE_LIMIT = 3;

  let images: ImageItem[] = [];
  let hasLoadedImages = false;
  let error: string | null = null;
  let currentIndex = 0;
  let currentPreviewUrl = "";
  let loadingIndices: number[] = [];
  let requestedIndex: number | null = null;
  let isCopying = false;

  let animDirection: AnimationDirection = "forward";
  let animationPhase: AnimationPhase = "none";
  let isAnimating = false;
  let pendingIndex: number | null = null;
  let previewCache = new Map<number, HTMLImageElement>();
  let pendingPreviewLoads = new Map<number, Promise<string>>();
  let currentImageListVersion = 0;
  let preloadGeneration = 0;
  let isDestroyed = false;

  $: folderPath = get(page).url.searchParams.get("path");

  onMount(async () => {
    if (!folderPath) {
      error = "Error: No path provided";
      hasLoadedImages = true;
      return;
    }

    try {
      const pairs = await invoke<ImagePair[]>("map_images", {
        path: folderPath,
      });
      images = pairs.map((path) => ({ path }));

      if (images.length > 0) {
        currentPreviewUrl = await loadPreview(currentIndex);
        void preloadNeighbors(currentIndex);
      }
    } catch (e) {
      console.error(e);
      error = "Error while loading imagelist";
    } finally {
      hasLoadedImages = true;
    }
  });

  onDestroy(() => {
    isDestroyed = true;
    preloadGeneration += 1;
    for (const preview of previewCache.values()) {
      preview.removeAttribute("src");
    }
    previewCache.clear();
  });

  function touchPreview(index: number, preview: HTMLImageElement) {
    previewCache.delete(index);
    previewCache.set(index, preview);
  }

  function trimPreviewCache(pinnedIndex: number) {
    while (previewCache.size > PREVIEW_CACHE_LIMIT) {
      const candidate = [...previewCache.entries()].find(
        ([index]) => index !== currentIndex && index !== pinnedIndex,
      );
      if (!candidate) return;

      const [index, preview] = candidate;
      previewCache.delete(index);
      preview.removeAttribute("src");
    }
  }

  function invalidatePreviews() {
    currentImageListVersion += 1;
    preloadGeneration += 1;
    for (const preview of previewCache.values()) {
      preview.removeAttribute("src");
    }
    previewCache.clear();
    pendingPreviewLoads.clear();
    loadingIndices = [];
  }

  async function loadPreview(index: number): Promise<string> {
    const cached = previewCache.get(index);
    if (cached) {
      touchPreview(index, cached);
      return cached.src;
    }

    const pending = pendingPreviewLoads.get(index);
    if (pending) return pending;

    const image = images[index];
    if (!image || !folderPath) throw new Error("Preview is unavailable");

    const imageListVersion = currentImageListVersion;
    loadingIndices = [...loadingIndices, index];
    const load = (async () => {
      try {
        const preview = new Image();
        preview.decoding = "async";
        preview.src = convertFileSrc(image.path.preview);
        await preview.decode();

        if (isDestroyed)
          throw new Error("Viewer was closed while loading a preview");
        if (imageListVersion !== currentImageListVersion) return preview.src;

        previewCache.set(index, preview);
        trimPreviewCache(index);
        return preview.src;
      } catch (e) {
        image.error = true;
        throw e;
      } finally {
        if (imageListVersion === currentImageListVersion) {
          loadingIndices = loadingIndices.filter(
            (loadingIndex) => loadingIndex !== index,
          );
        }
      }
    })();

    pendingPreviewLoads.set(index, load);
    try {
      return await load;
    } finally {
      if (pendingPreviewLoads.get(index) === load) {
        pendingPreviewLoads.delete(index);
      }
    }
  }

  async function preloadNeighbors(index: number) {
    const generation = ++preloadGeneration;
    for (const neighbor of [index + 1, index - 1]) {
      if (generation !== preloadGeneration || isDestroyed) return;
      if (neighbor < 0 || neighbor >= images.length) continue;

      try {
        await loadPreview(neighbor);
      } catch (e) {
        console.error(e);
      }
    }
  }

  async function transitionToImage(
    targetIndex: number,
    direction: AnimationDirection,
  ) {
    if (
      targetIndex < 0 ||
      targetIndex >= images.length ||
      targetIndex === currentIndex ||
      isAnimating
    ) {
      return;
    }

    isAnimating = true;
    requestedIndex = targetIndex;
    preloadGeneration += 1;
    try {
      const previewUrl = await loadPreview(targetIndex);
      requestedIndex = null;
      pendingIndex = targetIndex;
      currentPreviewUrl = previewUrl;
      animDirection = direction;
      animationPhase = "out";
    } catch (e) {
      console.error(e);
      requestedIndex = null;
      isAnimating = false;
    }
  }

  function handleOutTransitionEnd(event: TransitionEvent) {
    if (
      event.target !== event.currentTarget ||
      event.propertyName !== "transform" ||
      animationPhase !== "out" ||
      pendingIndex === null
    ) {
      return;
    }

    currentIndex = pendingIndex;
    currentPreviewUrl = previewCache.get(currentIndex)?.src ?? "";
    pendingIndex = null;
    animationPhase = "in";
  }

  function handleInAnimationEnd(event: AnimationEvent) {
    if (event.target !== event.currentTarget || animationPhase !== "in") {
      return;
    }

    animationPhase = "none";
    isAnimating = false;
    void preloadNeighbors(currentIndex);
  }

  async function nextImage() {
    await transitionToImage(currentIndex + 1, "forward");
  }

  async function returnToMainScreen() {
    await goto("/");
  }

  async function prevImage() {
    await transitionToImage(currentIndex - 1, "backward");
  }

  async function editImage() {
    if (isAnimating) return;

    const current = images[currentIndex];
    if (!current) return;

    isAnimating = true;
    isCopying = true;

    try {
      await invoke("copy_image_to_wanna_edit", {
        imagePath: current.path.raw,
      });
    } catch (e) {
      console.error("Error calling copy_image_to_wanna_edit:", e);
      isAnimating = false;
      return;
    } finally {
      isCopying = false;
    }

    if (currentIndex + 1 >= images.length) {
      isAnimating = false;
      return;
    }

    isAnimating = false;
    await transitionToImage(currentIndex + 1, "forward");
  }

  async function deleteImage() {
    if (isAnimating) return;

    const current = images[currentIndex];
    if (!current) return;

    isAnimating = true;
    isCopying = true;

    try {
      await invoke("move_image_pair_to_wanna_delete", {
        previewPath: current.path.preview,
        rawPath: current.path.raw,
      });
    } catch (e) {
      console.error("Error calling move_image_pair_to_wanna_delete:", e);
      isAnimating = false;
      return;
    } finally {
      isCopying = false;
    }

    images = images.filter((_, index) => index !== currentIndex);
    invalidatePreviews();
    pendingIndex = null;
    requestedIndex = null;
    animationPhase = "none";

    if (images.length === 0) {
      currentIndex = 0;
      currentPreviewUrl = "";
      isAnimating = false;
      return;
    }

    if (currentIndex >= images.length) currentIndex = images.length - 1;
    currentPreviewUrl = "";

    try {
      currentPreviewUrl = await loadPreview(currentIndex);
      void preloadNeighbors(currentIndex);
    } catch (e) {
      console.error(e);
    } finally {
      isAnimating = false;
    }
  }
</script>

<div class="viewer">
  <button
    class="back-button"
    type="button"
    aria-label="Zurück zur Ordnerauswahl"
    title="Zurück zur Ordnerauswahl"
    on:click={returnToMainScreen}
  >
    &larr;
  </button>

  {#if error}
    <div class="error">{error}</div>
  {/if}

  <div class="frame">
    {#if hasLoadedImages && images.length === 0 && !error}
      <div class="completed">Alle Bilder wurden durchgegangen.</div>
    {:else if images[currentIndex]}
      <div class="image-index" aria-live="polite">
        {currentIndex + 1}/{images.length}
      </div>
      {#key currentIndex}
        {#if currentPreviewUrl}
          <img
            src={currentPreviewUrl}
            alt=""
            class="slide"
            class:out-forward={animationPhase === "out" &&
              animDirection === "forward"}
            class:out-backward={animationPhase === "out" &&
              animDirection === "backward"}
            class:in-forward={animationPhase === "in" &&
              animDirection === "forward"}
            class:in-backward={animationPhase === "in" &&
              animDirection === "backward"}
            on:transitionend={handleOutTransitionEnd}
            on:animationend={handleInAnimationEnd}
          />
        {/if}
      {/key}

      {#if loadingIndices.includes(currentIndex) || (requestedIndex !== null && loadingIndices.includes(requestedIndex)) || isCopying}
        <div class="spinner"></div>
      {:else if images[currentIndex].error && !currentPreviewUrl}
        <div class="error">Preview could not be loaded</div>
      {/if}
    {/if}
  </div>

  {#if images.length > 0}
    <div class="controls">
      <button on:click={prevImage} disabled={currentIndex === 0 || isAnimating}>
        Previous
      </button>

      <button on:click={editImage} disabled={isAnimating}> Smash </button>

      <button
        class="delete-button"
        on:click={deleteImage}
        disabled={isAnimating}
      >
        Delete
      </button>

      <button
        on:click={nextImage}
        disabled={currentIndex + 1 >= images.length || isAnimating}
      >
        Pass
      </button>

      <button
        on:click={nextImage}
        disabled={currentIndex + 1 >= images.length || isAnimating}
      >
        Next
      </button>
    </div>
  {/if}
</div>

<style>
  :global(#svelte) {
    height: 100%;
  }

  .viewer {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    align-items: center;
  }

  .frame {
    position: relative;
    flex: 1;
    width: 100%;
    display: flex;
    justify-content: center;
    align-items: center;
    overflow: hidden;
  }

  .completed {
    padding: 1.5rem;
    text-align: center;
    font-size: 1.4rem;
    font-weight: 600;
  }

  .image-index {
    position: absolute;
    z-index: 1;
    top: 1rem;
    left: 50%;
    transform: translateX(-50%);
    color: #ffffff;
    font-size: 0.95rem;
    font-variant-numeric: tabular-nums;
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.9);
    pointer-events: none;
  }

  img {
    max-width: 95%;
    max-height: 95%;
    object-fit: contain;
    user-select: none;
    transition: opacity 0.2s ease;
  }

  .slide {
    position: absolute;
    transition:
      transform 0.18s ease,
      opacity 0.18s ease;
  }

  .out-forward {
    transform: translateY(-100vh);
    opacity: 0;
  }

  .out-backward {
    transform: translateY(100vh);
    opacity: 0;
  }

  .in-forward {
    animation: enter-from-bottom 0.18s ease both;
  }

  .in-backward {
    animation: enter-from-top 0.18s ease both;
  }

  @keyframes enter-from-bottom {
    from {
      transform: translateY(100vh);
      opacity: 0;
    }

    to {
      transform: translateY(0);
      opacity: 1;
    }
  }

  @keyframes enter-from-top {
    from {
      transform: translateY(-100vh);
      opacity: 0;
    }

    to {
      transform: translateY(0);
      opacity: 1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .slide {
      transition-duration: 1ms;
    }

    .in-forward,
    .in-backward {
      animation-duration: 1ms;
    }
  }

  .spinner {
    position: absolute;
    width: 48px;
    height: 48px;
    border: 5px solid rgba(255, 255, 255, 0.15);
    border-top: 5px solid #0a84ff;
    border-radius: 50%;
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .controls {
    margin-top: 1.4rem;
    margin-bottom: 2rem;
    display: flex;
    gap: 18px;
  }

  .back-button {
    position: absolute;
    z-index: 2;
    top: 1rem;
    left: 1rem;
    width: 42px;
    height: 42px;
    padding: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-size: 1.4rem;
    line-height: 1;
  }

  button {
    appearance: none;
    border: none;
    border-radius: 8px;
    padding: 0.6rem 1.4rem;
    font-size: 0.95rem;
    font-weight: 500;
    cursor: pointer;
    color: #ffffff;
    background-color: #3a3a3c;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
    transition:
      background-color 0.15s ease,
      transform 0.12s ease;
  }

  button:hover:not(:disabled) {
    background-color: #48484a;
  }

  .delete-button {
    background-color: #a83232;
  }

  .delete-button:hover:not(:disabled) {
    background-color: #c43d3d;
  }

  button:active:not(:disabled) {
    transform: scale(0.97);
  }

  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .error {
    margin-bottom: 0.8rem;
    font-size: 0.9rem;
    color: #ff453a;
  }
</style>
