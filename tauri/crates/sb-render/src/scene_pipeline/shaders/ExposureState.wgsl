// What the auto exposure measured. All of it is 0 without one, which changes nothing.
struct exposureState {
    // How much brighter the picture is made, in stops, and where that is heading
    ev: f32,
    targetEv: f32,
    // The mean of the light as a power of 2, without the exposure of the map
    meanLog: f32,
    // 1 once something was measured
    valid: f32,
}
