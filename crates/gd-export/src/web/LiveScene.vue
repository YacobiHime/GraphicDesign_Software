<script setup lang="ts">
// 動くイベントCGの部品。figure.js を包むだけで、計算はしていません。
// この部品と scene.d.ts を src の中へ写し、残りは public の中に置いて使います。
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import type { EffectName, LoadOptions, Person, Scene, ShotName } from "./scene";

const props = defineProps<{
  /** 書き出したフォルダの場所。「/scene/」など */
  src: string;
  shot?: ShotName;
  effects?: Partial<Record<EffectName, boolean>>;
  busy?: boolean;
  /** 音、せりふの文字、true など */
  talk?: HTMLMediaElement | AudioNode | string | number | boolean | null;
  /** だれが話すか。書かなければ全員 */
  who?: Person;
  options?: LoadOptions;
}>();
const emit = defineEmits<{ ready: [scene: Scene]; shot: [name: ShotName | ""]; end: [name: ShotName | ""]; error: [error: unknown] }>();

const box = ref<HTMLElement>();
const scene = shallowRef<Scene>();
let turn = 0;

function scatter() {
  for (const [name, on] of Object.entries(props.effects ?? {})) scene.value?.effect(name as EffectName, on as boolean);
}
async function open() {
  close();
  const mine = ++turn;
  try {
    const base = new URL(props.src.endsWith("/") ? props.src : props.src + "/", document.baseURI).href;
    const { load } = (await import(/* @vite-ignore */ base + "figure.js")) as typeof import("./scene");
    if (mine !== turn || !box.value) return;
    const s = await load(base, box.value, { ...props.options, ...(props.shot ? { shot: props.shot } : {}) });
    // 読んでいる間に、片付けられたり、別の絵に替わったりした時
    if (mine !== turn) return s.stop();
    scene.value = s;
    s.on("shot", (name) => emit("shot", name));
    s.on("end", (name) => emit("end", name));
    if (props.busy) s.busy(true);
    if (props.talk) s.talk(props.talk, props.who);
    scatter();
    emit("ready", s);
  } catch (e) {
    if (mine === turn) emit("error", e);
    console.error(e);
  }
}
function close() {
  turn++;
  scene.value?.stop();
  scene.value = undefined;
}

onMounted(open);
onBeforeUnmount(close);
watch(() => props.src, open);
watch(() => props.shot, (v) => v && scene.value?.shot(v));
watch(() => props.busy, (v) => scene.value?.busy(!!v));
watch(
  () => [props.talk, props.who] as const,
  ([talk, who], [, before]) => {
    // 話す人が替わったら、前の人の口を閉じる
    if (who !== before) scene.value?.talk(false, before);
    scene.value?.talk(talk ?? false, who);
  },
);
watch(() => props.effects, scatter, { deep: true });
// 同じ動きをもう一度出したい時は、ref から scene.shot("一気に迫る") を呼びます
defineExpose({ scene });
</script>

<template>
  <div ref="box" class="live-scene"></div>
</template>

<style scoped>
.live-scene {
  width: 100%;
  height: 100%;
  overflow: hidden;
}
</style>
