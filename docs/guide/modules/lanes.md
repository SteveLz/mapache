# Lanes (module)

English · [Español](../es/modules/lanes.md)

Draw and tag a road's lanes from a top-down diagram: lane counts in each
direction, turn arrows, bus and bike lanes, and curbside parking. Enable
the module in **Settings → Modules**; selecting a road or a cycle path adds the
**Lanes** panel in the right sidebar.

![A road selected: its lanes each way in the Lanes panel, drawn lane by lane on the map with bus lanes and turn arrows](../images/lanes.jpg)

> [!WARNING]
> **The drawing is not reality.** Lanes are drawn from the tags,
> approximately, and the drawing can have mistakes. It helps you see
> whether the tagging may be right or wrong, but it isn't the truth. Don't
> change tags to make the drawing look better: tag what is really on the
> road.

## In the Lanes panel

The diagram shows the road looking along its drawn direction (matching
its direction arrows on the map):

- **One way**: **Yes** or **No** (`oneway=yes`, `oneway=no`), keeping
  the number of lanes. Made one-way, the lanes that went against the way
  and a center lane go along it, without markings of their own (theirs
  were for the other direction), and the center line goes. Made two-way,
  every lane keeps its direction and markings; add the other direction's
  with its count. A road drawn against its traffic (`oneway=-1`) shows
  **Yes**: Reverse way turns it into `oneway=yes`, its traffic as it was.
- **Lanes against a one-way road's traffic**, such as a bus lane: drawn
  on their side, with their own count, where the road has
  `lanes:backward`, or bus lanes that way (`lanes:psv:backward=1`,
  `psv:lanes:backward=designated`; also with `bus`) and lanes left for
  the rest of the traffic. Changing its lanes also writes
  `lanes:backward` if it was missing. On a road drawn against its traffic
  (`oneway=-1`) they are the `forward` ones. Where the way runs is also
  said by direction here (`placement:forward`, `placement:backward`).
- **Lane counts**: click the side arrows, drag the number sideways, or
  double-click it to type a count. On a two-way road, and on a one-way
  road with a lane against its traffic (see above), the two counts are
  at the panel's sides, in the order of the diagram: the arrow up is along the way, the
  arrow down against it (on the left where traffic keeps right). A
  two-way road with one lane (`lanes=1`) has it shared by both
  directions, as the OSM wiki reads it (a narrow road where drivers pass
  each other): the diagram shows one lane with arrows both ways, and a
  lane more either way makes one each way. Down to one lane, the other
  is shared too. Check **Center turn lane** to add a
  shared center lane (`lanes:both_ways=1` with
  `turn:lanes:both_ways=left`, or `right` in left-hand traffic). Roads
  without lane tags have a hatched diagram with **Add lanes** in it,
  which sets the usual count (two on a two-way road, one each way; one
  on a one-way road), and their counts show **not set** until you set a
  number; down to `0`,
  the count is removed again (Mapache never writes `lanes=0`: an
  unmarked road is said with **Lane markings**).
- **Per-lane attributes**: **click a lane** to edit its turn arrows,
  mark it as a bus lane, set additional vehicle access, enter its width,
  or allow lane changes **To the left** or **To the right**. Click
  **Whole road** (or click the lane again) to return to road-level
  fields. A road that says it once for all its lanes (`change=no`, or
  `change:forward` and `change:backward`) keeps it so until you make one
  lane different: then it is written lane by lane (`change:lanes`).
- **Roads only for buses**: where the road's own tags close it to general
  traffic and let buses in (`access=no` or `motor_vehicle=no` with
  `bus` or `psv`), or it is a `highway=busway`, all its lanes are shown
  as bus lanes. **Bus lane** is then ticked and can't be changed lane by
  lane: edit the road's access instead. If the road also says which lanes
  are for buses (`psv:lanes`, `lanes:bus`…), only those are. A road
  closed only at certain times (`access:conditional`) isn't shown so.
- **Bus lanes for taxis too**: they say "BUS TAXI" on the map, and "Bus"
  and "Taxi" in the diagram, where the tags use `psv` (public service
  vehicles, taxis among them) or let taxis into a `bus` lane
  (`taxi:lanes`, or as many `lanes:taxi` as `lanes:bus`). Tagged only
  with `bus`, or with `taxi=no`, they say "BUS". On a stretch too short
  for both words, even smaller, the map shows "BUS".
- **Turn arrows for some vehicles only**: where buses, taxis or bikes may
  go where the rest of the lane can't (`turn:bus:lanes`,
  `turn:psv:lanes`, `turn:taxi:lanes`, `turn:bicycle:lanes`), a smaller
  arrow behind the lane's, near the junction, says where they may go
  besides, with "BUS", "TAXI" or a bike. If they can't take all of the
  lane's turns, it has all of theirs. The diagram has it too, and says it
  in words when you hover over the lane. To change them, click the lane
  and pick the vehicle in **Arrows for**: the buttons then set that
  vehicle's arrows, which start as the lane's. **No arrows of their own**
  gives it those of the rest again. They follow their lane when you add or
  remove lanes.
- **Bike lanes among the lanes**: `lanes` doesn't count bike lanes, but
  the tags that go lane by lane do (`lanes=3` with
  `turn:lanes=left|through|through|right` and
  `bicycle:lanes=no|no|designated|no`). The diagram and the map show
  them all, the bike lane in green where it is, and the count stays 3.
  When more lanes are tagged one by one than `lanes` says and nothing
  says why, a warning offers the other number; until you choose, editing
  a lane keeps both as they were.
- **Other tags by lane** (`destination:lanes`, `maxspeed:lanes`,
  `vehicle:lanes`…) keep up with the count: a new lane has no value in
  them, and a removed lane takes its own away.
- **Lane markings**: whether the lanes are painted, **Yes** or **No**
  (No writes `lane_markings=no`; Yes removes it, as painted is the usual
  case, so a road that doesn't say `lane_markings=no` shows Yes). Without markings the lane count stays, as how many vehicles fit
  side by side, and neither the diagram nor the map draws lines between
  the lanes.
- **Center line**: the line between the two directions (`divider`):
  **None**, **Dashed**, **Solid** or **Double solid**. Only on two-way
  roads with more than one lane, as a one-way road or a single lane
  shared by both directions has nothing to divide.
- **Wrong tagging** shows a warning with its fixes, for you to choose:
  a painted center line with `lane_markings=no` (**Remove the center
  line** or **The lanes are marked**), a `divider` on a one-way or
  single-lane road (**Remove divider**), and `lanes=0` (the old way of
  saying no markings, which the wiki calls a mistake: **Use
  lane_markings=no**).
- **Placement**: **The way runs along** (`placement`), above the
  diagram, aligns the centerline with adjacent segments. Triangles over
  the diagram mark the places the way may run along (the middle of the
  road, and each lane's edges and middle); the filled one is where it
  runs, and clicking another puts it there.
- **Bike lanes and parking**: a list for each side, left and right at
  the panel's sides with the name between them. A bike lane is none, a
  painted lane, or a separated track, with which way it is ridden below
  it. Parking is none, lane, bay, half
  on curb, or on curb, with below it how cars stand, the restriction,
  the fee, the maximum stay, and who may park.
- **Change lanes from here**: splits the road where you click so the
  next section can carry different lane tags.
- **Cycle paths** of their own (`highway=cycleway`) have the panel too,
  with their lanes in green: one-way or not, the lane counts, each lane's
  arrows, width and lane changes, the markings, the center line and
  **Change lanes from here**. What only roads have (bus lanes, vehicle
  access, a center turn lane, placement, side bike lanes and parking)
  isn't there.
- **Snap curbs to the road's edges**: aligns `barrier=kerb` nodes on
  the road's crossings to the outer edges of its drawn lanes.

The panel writes standard OSM tags (`lanes`, `lanes:forward|backward`,
`turn:lanes`, `bus:lanes`, `cycleway:left|right`, and `parking:*`) and
reads all common tagging variants.

## Lane connections

Select a junction node where roads with lane tags meet to open **Lane
connections**, a diagram showing numbered lanes on every approach. Click
an incoming road, pick one of its lanes, and then click the outgoing
lanes it connects to; clicking an outgoing lane again cycles through
connected, connected via lane change, and disconnected. This writes a
`type=connectivity` relation. Roads must terminate at the junction —
click **Split the roads here** to split any way passing straight
through.

Each road has a letter, and its `ref` if it has one, to tell apart roads
of the same name; pointing at a road, or at its row below, highlights it
on the map. Roads that leave the junction so close together that their
lanes would overlap are drawn side by side, in their order, and then bend
toward where each one goes. Roads that only come in are dimmed until you
pick them; clicking one of their lanes picks the road and the lane at
once.

While the junction is selected, the map shows only the connections of the
road you picked: solid where the lane goes straight on to the other,
dashed where it takes a lane change. With a lane picked, it shows only
that lane's.

## On the map

- **Lane rendering (`V`)**: **View → Roads with their lanes** (on by
  default) draws lane-tagged roads at their lane width when zoomed in,
  complete with lane markings, turn arrows, red bus lanes, green bike
  lanes, and smooth junction geometry. Cycle paths of their own
  (`highway=cycleway`) whose lanes are tagged are drawn too, as bike
  lanes, their `width` shared among them. Straight lanes show their arrow
  before the end of the road; turning lanes repeat their arrow roughly
  every 50 m (configurable) so you can see where the turn lane begins.
  **View → Zebra crossings** draws marked crossings on top.
- **Stop lines**: drawn where lanes enter a junction, and at traffic
  signals, stop signs, or give-way signs mapped before a junction
  (dashed for give-way). Mapache determines which traffic direction a
  sign applies to from `direction` or `traffic_signals:direction`; if
  absent, it uses the road's one-way direction, or the direction toward
  a single nearby junction. If the direction is ambiguous, no stop line
  is drawn.
- **Lanes that don't meet**: where a road goes on with more lanes or
  fewer and the tags don't say how, it is drawn with a step, marked in
  amber with a **?**. Point at it to see what to check: the number of lanes
  of both roads, and their placement (`placement`, where each way runs).
  When the tags say which side the lane is on, the road opens gradually
  and the mark goes.
- **Opacity and quick toggle**: use the **Opacity** slider (20 to 100%)
  below the option to see underlying aerial imagery markings or click
  features beneath the lanes. Press `V` (or run **Roads with their
  lanes: show/hide** in `Ctrl+K` / `⌘K`; customizable in **Settings →
  Keyboard and mouse**) to toggle the overlay.

## Validator checks

The Lanes module checks for:

- Tags by lane (`turn:lanes`, `bus:lanes`, `change:lanes`,
  `destination:lanes`, `maxspeed:lanes`, `vehicle:lanes`…) for another
  number of lanes than the count says, or that disagree with each other.
  More than `lanes` is fine when the extra ones are lanes no car uses
  (bike or motorcycle lanes).
- Forward and backward lane counts that don't add up to `lanes`.
- More than 50 lanes: such a number isn't read.
- Unknown turn arrow values, those for some vehicles only too
  (`turn:bus:lanes`).
- Directional lane keys used on a one-way road (unless it has lanes
  against its traffic), or bare `turn:lanes` on a two-way road.
- Crossing curb nodes that are out of line with the crossing (with a
  one-click fix to snap curbs to the road's edges).
- Legacy `parking:lane` tags (with a one-click migration to
  `parking:*`) and parking orientation tagged without parking.

The Mapache pack (a default pack, in **Settings > Packs**) checks lane
tags as the OSM wiki has them, with or without the module:

- `lanes=0`, with a fix to `lane_markings=no`.
- A lane count that isn't a whole number (`lanes=1.5`, `lanes=none`).
- A painted center line (`divider=dashed_line`, `solid_line`,
  `double_solid_line`) together with `lane_markings=no`.
- `divider` on a one-way road (including roundabouts and motorways) or
  on a road with one lane, with a fix to remove it.
- `oneway=-1`, as information: the wiki recommends reversing the way and
  tagging `oneway=yes`, which its fix does (Reverse way).

## Settings

> [!TIP]
> Left- or right-hand traffic is detected automatically from the
> country, with a road's own `driving_side` tag taking precedence. You
> can override the driving side globally in **Settings → Modules →
> Lanes**.

In **Settings → Modules → Lanes**, you can also configure:

- **Detail distance** (**Closer**, **Usual**, **Farther** — farther
  shows more lane-rendered roads at lower zooms, at a higher drawing
  cost).
- **Repeating turn arrows** (toggle and spacing, 20 to 200 m).
- **Mid-block stop lines** at traffic signals, stop signs, and give-way
  signs (junction stop lines are always shown).
- **Bus and bike lane colors**, to match local road markings.
- **Center lines**: the color of the place (yellow in most of the
  Americas, Norway, and parts of Asia; white elsewhere; where yellow
  marks no overtaking, as in Japan, Australia, or Argentina, yellow on
  roads with `overtaking=no`), or **White** or **Yellow** everywhere.
