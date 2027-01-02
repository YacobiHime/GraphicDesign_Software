<script setup lang="ts">
// 動く立ち絵の部品。figure.js を包むだけで、計算はしていません。
// この部品と figure.d.ts を src の中へ写し、残りは public の中に置いて使います。
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import type { FaceName, Figure, LoadOptions, SceneName, Wears } from "./figure";

const props = defineProps<{
  /** 書き出したフォルダの場所。「/mina/」など */
  src: string;
  scene?: SceneName;
  face?: FaceName | null;
  /** 形勢。-1〜1 */
  mood?: number;
  busy?: boolean;
  /** 音、せりふの文字、true など */
  talk?: HTMLMediaElement | AudioNode | string | number | boolean | null;
  wear?: Partial<Wears>;
  /** 見る先。画面の中の場所 */
  look?: [number, number] | null;
  options?: LoadOptions;
}>();
const emit = defineEmits<{ ready: [figure: Figure]; scene: [name: SceneName | ""]; error: [error: unknown] }>();

const box = ref<HTMLElement>();
const figure = shallowRef<Figure>();
let turn = 0;

function dress() {
  for (const [what, option] of Object.entries(props.wear ?? {})) figure.value?.wear(what as never, option as never);
}
async function open() {
  close();
  const mine = ++turn;
  try {
    const base = new URL(props.src.endsWith("/") ? props.src : props.src + "/", document.baseURI).href;
    const { load } = (await import(/* @vite-ignore */ base + "figure.js")) as typeof import("./figure");
    if (mine !== turn || !box.value) return;
    const f = await load(base, box.value, props.options);
    // 読んでいる間に、片付けられたり、別の人に替わったりした時
    if (mine !== turn) return f.stop();
    figure.value = f;
    f.on("scene", (name) => emit("scene", name));
    if (props.scene) f.scene(props.scene);
    if (props.face) f.face(props.face);
    if (props.mood != null) f.mood(props.mood);
    if (props.busy) f.busy(true);
    if (props.look) f.look(...props.look);
    if (props.talk) f.talk(props.talk);
    dress();
    emit("ready", f);
  } catch (e) {
    if (mine === turn) emit("error", e);
    console.error(e);
  }
}
function close() {
  turn++;
  figure.value?.stop();
  figure.value = undefined;
}

onMounted(open);
onBeforeUnmount(close);
watch(() => props.src, open);
watch(() => props.scene, (v) => v && figure.value?.scene(v));
watch(() => props.face, (v) => figure.value?.face(v ?? null));
watch(() => props.mood, (v) => figure.value?.mood(v ?? 0));
watch(() => props.busy, (v) => figure.value?.busy(!!v));
watch(() => props.talk, (v) => figure.value?.talk(v ?? false));
watch(() => props.look, (v) => (v ? figure.value?.look(...v) : figure.value?.look()));
watch(() => props.wear, dress, { deep: true });
// 同じ場面をもう一度出したい時は、ref から figure.scene("指す") を呼びます
defineExpose({ figure });
</script>

<template>
  <div ref="box" class="live-figure"></div>
</template>

<style scoped>
.live-figure {
  width: 100%;
  height: 100%;
}
</style>
