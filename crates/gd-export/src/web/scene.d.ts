// 「@NAME@」の、名前の一覧と使い方。書き出すたびに作り直します。

/** カメラの動き。ソフトの「カメラと演出」で決めた名前。 */
export type ShotName = @SHOTS@;
/** 舞う物。 */
export type EffectName = @EFFECTS@;
/** 口を動かせる人の番号。 */
export type Person = @PEOPLE@;

export interface LoadOptions {
  /** 始めのカメラの動き。書かなければ、一番上の物 */
  shot?: ShotName;
  /** 始めに出す舞う物。書かなければ全部 */
  effects?: Partial<Record<EffectName, boolean>>;
  /** マウスや指の方へ、少しだけ視点を動かすか。書かなければ、ソフトで決めた通り */
  follow?: boolean;
  /** 始めからコマ数を落とす */
  busy?: boolean;
  /** 画面とは別の所（Worker）で描くか。書かなければ、使える機器では使う */
  worker?: boolean;
  /** 絵の大きさ。書かなければ、機器に合わせる */
  quality?: "auto" | "small" | "large";
  /** 動きを減らすか。書かなければ、機器の設定に合わせる */
  calm?: boolean | "auto";
  /** 高精細な画面で、何倍まで細かく描くか。書かなければ3 */
  maxPixelRatio?: number;
  /** 自分で`tick`を呼んで進める */
  manual?: boolean;
}

export interface Scene {
  readonly name: string;
  readonly canvas: HTMLCanvasElement;
  readonly shots: ShotName[];
  readonly effects: EffectName[];
  readonly people: Person[];
  /** 今のカメラの動き */
  readonly now: ShotName | "";
  readonly stats: { fps: number; worker: boolean; width: number; height: number };
  /** カメラを動かす。今の場所から、なめらかにつながる。同じ名前を呼ぶと、始めからやり直す */
  shot(name: ShotName): boolean;
  /** 花びらや雪を、出すか止める。ゆっくり変わる */
  effect(name: EffectName, on?: boolean): boolean;
  /** 画面の中の場所（マウスの`clientX`と`clientY`など）へ、少しだけ視点を動かす。何も渡さなければ、戻す */
  look(x?: number | null, y?: number | null): boolean;
  /** 口を動かす。音、せりふの文字、`true`、声の大きさ（0〜1）。`false`で閉じる。`who`を書かなければ全員 */
  talk(what: HTMLMediaElement | AudioNode | string | number | boolean | null, who?: Person): boolean;
  /** 思考エンジンが動いている間は、コマ数を落とす */
  busy(on?: boolean): boolean;
  /** 一時停止。`false`で再開 */
  pause(on?: boolean): void;
  /** `manual`の時だけ。秒を進めて描く */
  tick(seconds: number): boolean;
  /** `shot`はカメラが変わった時、`end`は1回だけの動きが終わった時に呼ばれる。返る関数を呼ぶと、やめる */
  on(kind: "shot" | "end", f: (name: ShotName | "") => void): () => void;
  on(kind: "fps", f: (fps: number) => void): () => void;
  /** 片付ける。もう使えなくなる */
  stop(): void;
}

/** `src`はこのフォルダの場所、`place`は`<canvas>`か、絵を入れる要素。 */
export declare function load(src: string, place: HTMLElement, options?: LoadOptions): Promise<Scene>;
