// What a plugin.js is given and answers, for your editor to say as you write:
// put it beside plugin.js, with jsconfig.json. Made from plugin.wit 0.2.

declare namespace mapache {
  /**
   * An object: "n123", "w-5", "r7". A negative number is an object not
   * uploaded yet: it changes on uploading, so it isn't to be kept.
   * In edits also "new:1", "new:house"…: an object the same edits make.
   */
  type Id = string;
  /** Degrees. */
  interface Place {
    lat: number;
    lon: number;
  }
  interface Tag {
    key: string;
    value: string;
  }
  interface Member {
    id: mapache.Id;
    role: string;
  }
  interface Object {
    id: mapache.Id;
    tags: mapache.Tag[];
    /** A way's nodes, in order. Empty for the others. */
    nodes: mapache.Id[];
    /**
     * Where each of `nodes` is, or a node itself (one place). None: not
     * downloaded. A relation has none: ask for its members.
     */
    places: (mapache.Place | undefined)[];
    members: mapache.Member[];
    /** Changed since it was downloaded, or new. */
    edited: boolean;
    /** Known only by its id: not downloaded. */
    incomplete: boolean;
  }
  /**
   * They say how objects end up, and are made all or none. Two that differ
   * about the same (two places for a node) are an error. A "new:…" id is of
   * your choice, and names its object in the edits after the one that makes
   * it.
   */
  type Edit =
    /** The object, the key, and its value (none takes the tag off). */
    | { tag: "set-tag"; val: [mapache.Id, string, string | null | undefined] }
    /** A "new:…" id, where, and its tags. */
    | { tag: "add-node"; val: [mapache.Id, mapache.Place, mapache.Tag[]] }
    /**
     * A "new:…" id, its nodes in order, and its tags. An area ends with the
     * node it starts with.
     */
    | { tag: "add-way"; val: [mapache.Id, mapache.Id[], mapache.Tag[]] }
    /** A "new:…" id, its members in order, and its tags. */
    | { tag: "add-relation"; val: [mapache.Id, mapache.Member[], mapache.Tag[]] }
    | { tag: "move-node"; val: [mapache.Id, mapache.Place] }
    /**
     * All the nodes a way has from now on. One it no longer has goes too, if
     * it has no tags and nothing else has it.
     */
    | { tag: "set-nodes"; val: [mapache.Id, mapache.Id[]] }
    /** All the members a relation has from now on. */
    | { tag: "set-members"; val: [mapache.Id, mapache.Member[]] }
    /**
     * It leaves the ways and relations it is in. A way takes its nodes along,
     * those without tags that nothing else has.
     */
    | { tag: "delete"; val: mapache.Id };
  interface Outcome {
    edits: mapache.Edit[];
    /** What is selected afterwards ("new:…" too). Empty: as it was. */
    select: mapache.Id[];
    /** Said to the user once it is done: "3 had a number already". */
    message?: string | null;
  }
  /** Never an error: those stop an upload, which is Mapache's to say. */
  type Severity = "warning" | "info";
  interface Fix {
    /** Said on its button: "Change to Main Street". */
    label: string;
    /** Only of the objects its issue or its finding names, and new ones. */
    edits: mapache.Edit[];
  }
  /** Its title is its check's, in `plugin.json`. */
  interface Issue {
    severity: mapache.Severity;
    /** What is particular to this one. */
    detail: string;
    /** The objects it is about, at least one. */
    ids: mapache.Id[];
    /** The tag it is about, shown under its field. */
    key?: string | null;
    fix?: mapache.Fix | null;
    /** Where on them, for a click to go there: a crossing, a gap. */
    at?: mapache.Place | null;
  }
  /** A part of the map, in degrees. */
  interface Area {
    south: number;
    west: number;
    north: number;
    east: number;
  }
  /**
   * Something an action found, a row of its list. It needs objects, a
   * place, or both: a click on it goes there.
   */
  interface Finding {
    title: string;
    detail: string;
    severity: mapache.Severity;
    ids: mapache.Id[];
    at?: mapache.Place | null;
    /** A page about it, on one of the plugin's sites. */
    link?: string | null;
    /**
     * Never shown: what `review` needs to know of it, such as the address
     * that the site gives. 10,000 characters at most.
     */
    data?: string | null;
  }
  /**
   * What `review` says of a finding. What it leaves out stays as `act` had
   * it.
   */
  interface Reviewed {
    /** Which one: its place in the list given, from 0. */
    finding: number;
    title?: string | null;
    detail?: string | null;
    severity?: mapache.Severity | null;
    ids?: mapache.Id[] | null;
    at?: mapache.Place | null;
    /** Offered on its row: it is made only if the user says so. */
    fix?: mapache.Fix | null;
  }
  type Level = "info" | "warning" | "error";
  interface Foot {
    at: mapache.Place;
    /** How far it is, and how far along the line. */
    metres: number;
    along: number;
    /** The piece of the line it is on: 0 from its first place to its second. */
    piece: number;
  }
  interface Crossing {
    at: mapache.Place;
    /** The piece of each line it is on. */
    pieceA: number;
    pieceB: number;
  }
  /** An object, `{ highway: "service" }`, or a list as an object of the map has it. */
  type Tags = { [key: string]: string } | mapache.Tag[];
  /**
   * Run one of the tools `plugin.json` lists on the selection. `params`
   * is a JSON object with a value for every parameter it lists. The error
   * is shown to the user.
   */
  type Run = (tool: string, selection: mapache.Id[], params: any) => mapache.Outcome;
  /**
   * Run one of the checks `plugin.json` lists on some of the objects it
   * asks for. Called again until all were seen, away from the interface.
   */
  type Check = (check: string, objects: mapache.Object[]) => mapache.Issue[];
  /**
   * Run one of the actions `plugin.json` lists on the part of the map in
   * view, away from the interface. It isn't given the open data: `get` and
   * `find` find nothing. What it finds is shown as a list. `params` is a JSON
   * object, empty for now. The error is shown to the user.
   */
  type Act = (action: string, area: mapache.Area, params: any) => mapache.Finding[];
  /**
   * Look at some of what an action found beside the open data, away from the
   * interface: which still stand, and how to fix them. One it doesn't answer
   * about is left out. Called again until all were seen, and all over again
   * when the data changes. It has the objects the findings name and what
   * `review` asks for in `plugin.json`, and never the network: it adds no
   * links, and `act` isn't told what it saw. `params` are those of `act`.
   */
  type Review = (action: string, area: mapache.Area, findings: mapache.Finding[], params: any) => mapache.Reviewed[];
}

declare const host: {
  /** Said to whoever writes the plugin. */
  log(level: mapache.Level, text: string): void;
  /**
   * The objects with these ids. Those not there are left out. More than
   * the 64 MB a plugin has, at once, stops it.
   */
  get(ids: mapache.Id[]): mapache.Object[];
  /**
   * The points, ways and relations that match a search and are within so
   * many metres (1000 at most) of a place: the nearest first, and no more
   * than `most` of them (10,000 at most). The search as in Mapache's. How far
   * an area is, is how far its outline is. In a check, only what `around`
   * asks for in `plugin.json` is there to be found.
   */
  find(query: string, near: mapache.Place, metres: number, most: number): mapache.Id[];
  /**
   * The ways a node is in, and the relations an object is a member of. In a
   * check, those of them it was given.
   */
  parents(id: mapache.Id): mapache.Id[];
  /**
   * What the keys are worth, each value once and in order, on what `find`
   * would give, without a copy of each object: far quicker for many. "name:*"
   * is every key that starts so; 100 at most.
   */
  values(query: string, keys: string[], near: mapache.Place, metres: number): string[];
  /**
   * Whether all of what is that near was downloaded. If it wasn't, what
   * isn't there may still exist. Never beyond 1000 metres.
   */
  loaded(near: mapache.Place, metres: number): boolean;
  /** The interface's language: "en", "es", "pt-BR". */
  language(): string;
};

/**
 * Measures and places on the ellipsoid, in metres and degrees. What it is
 * given is taken as the map keeps places, to about a centimetre. A place that
 * isn't on Earth gives not a number (NaN), none or nothing. A ring is the line
 * around an area, its first place repeated at the end or not.
 */
declare const geometry: {
  distance(a: mapache.Place, b: mapache.Place): number;
  length(line: mapache.Place[]): number;
  /** Square metres. */
  area(ring: mapache.Place[]): number;
  /** Whether a place is inside. */
  inside(ring: mapache.Place[], at: mapache.Place): boolean;
  /** The direction from one place to another, clockwise from north: 0 to 360. */
  bearing(a: mapache.Place, b: mapache.Place): number;
  /** The place so many metres away in a direction. */
  towards(from: mapache.Place, bearing: number, metres: number): mapache.Place | undefined;
  /**
   * The place so many metres along a line, or its nearer end when that
   * is off it. None for a line without places.
   */
  along(line: mapache.Place[], metres: number): mapache.Place | undefined;
  /** The place of a line nearest another. None for one of fewer than two. */
  nearest(line: mapache.Place[], to: mapache.Place): mapache.Foot | undefined;
  /**
   * Where two lines cross or touch, along the first, each place once; the
   * first 10,000. Not where they run together.
   */
  crossings(a: mapache.Place[], b: mapache.Place[]): mapache.Crossing[];
  /**
   * The line moved sideways: to its right, or its left when negative. A ring
   * (first and last the same) stays one.
   */
  offset(line: mapache.Place[], metres: number): mapache.Place[];
};

/** Only for actions: a tool or a check that asks is refused. */
declare const net: {
  /**
   * The text at an https address of one of the sites in "network" of
   * `plugin.json`. The error is for the user.
   */
  fetch(url: string): string;
};

/** Edits, written shorter: `edit.setTag(way.id, "lit", "yes")`. */
declare const edit: {
  /** The object, the key, and its value (none takes the tag off). */
  setTag(id: mapache.Id, key: string, value: string | null): mapache.Edit;
  /** A "new:…" id, where, and its tags. */
  addNode(id: mapache.Id, place: mapache.Place, tags?: mapache.Tags): mapache.Edit;
  /**
   * A "new:…" id, its nodes in order, and its tags. An area ends with the
   * node it starts with.
   */
  addWay(id: mapache.Id, nodes: mapache.Id[], tags?: mapache.Tags): mapache.Edit;
  /** A "new:…" id, its members in order, and its tags. */
  addRelation(id: mapache.Id, members: mapache.Member[], tags?: mapache.Tags): mapache.Edit;
  moveNode(id: mapache.Id, place: mapache.Place): mapache.Edit;
  /**
   * All the nodes a way has from now on. One it no longer has goes too, if
   * it has no tags and nothing else has it.
   */
  setNodes(id: mapache.Id, nodes: mapache.Id[]): mapache.Edit;
  /** All the members a relation has from now on. */
  setMembers(id: mapache.Id, members: mapache.Member[]): mapache.Edit;
  /**
   * It leaves the ways and relations it is in. A way takes its nodes along,
   * those without tags that nothing else has.
   */
  delete(id: mapache.Id): mapache.Edit;
};

/** Its lines go to the plugin's log. */
declare const console: { [level in "log" | "info" | "debug" | "warn" | "error"]: (...values: any[]) => void };
