// 「@NAME@」の、名前の一覧と使い方。書き出すたびに作り直します。

/** 場面。ソフトの「場面」で決めた名前。 */
export type SceneName = @SCENES@;
/** 表情。 */
export type FaceName = @FACES@;
/** 動き。ふだんは場面を使い、動きだけを出したい時に使います。 */
export type MoveName = @MOVES@;
/** 服などの差分。 */
export interface Wears @WEARS@

export interface LoadOptions {
  /** 始めの場面。書かなければ「待機」 */
  scene?: SceneName;
  face?: FaceName;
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

export interface Figure {
  readonly name: string;
  readonly canvas: HTMLCanvasElement;
  readonly scenes: SceneName[];
  readonly faces: FaceName[];
  readonly moves: MoveName[];
  readonly wears: { [K in keyof Wears]: Wears[K][] };
  /** 今の場面。1回だけの場面が終わると「待機」に戻る */
  readonly now: SceneName | "";
  readonly stats: { fps: number; worker: boolean; width: number; height: number };
  /** 場面を伝える。今の姿勢から、なめらかにつながる */
  scene(name: SceneName): boolean;
  /** 表情を決める。`null`なら、場面に合わせる */
  face(name: FaceName | null): boolean;
  play(name: MoveName): boolean;
  wear<K extends keyof Wears>(what: K, option: Wears[K] | null): boolean;
  /** 形勢。-1（苦しい）〜1（良い）。表情と息が、ゆっくり変わる */
  mood(value: number): boolean;
  /** 画面の中の場所（マウスの`clientX`と`clientY`など）を見る。何も渡さなければ、やめる */
  look(x?: number | null, y?: number | null): boolean;
  /** 口を動かす。音、せりふの文字、`true`、声の大きさ（0〜1）。`false`で閉じる */
  talk(what: HTMLMediaElement | AudioNode | string | number | boolean | null): boolean;
  /** 思考エンジンが動いている間は、コマ数を落とす */
  busy(on?: boolean): boolean;
  /** 一時停止。`false`で再開 */
  pause(on?: boolean): void;
  /** `manual`の時だけ。秒を進めて描く */
  tick(seconds: number): boolean;
  /** 場面が変わった時に呼ばれる。返る関数を呼ぶと、やめる */
  on(kind: "scene", f: (name: SceneName | "") => void): () => void;
  on(kind: "fps", f: (fps: number) => void): () => void;
  /** 片付ける。もう使えなくなる */
  stop(): void;
}

/** `src`はこのフォルダの場所、`place`は`<canvas>`か、立ち絵を入れる要素。 */
export declare function load(src: string, place: HTMLElement, options?: LoadOptions): Promise<Figure>;

/** 思考エンジンの評価値を、形勢の-1〜1に直す。詰みは`Infinity`か`-Infinity`。 */
export declare function moodFromScore(score: number): number;
