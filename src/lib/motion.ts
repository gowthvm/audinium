// Spring physics motion utility.
//
// Movement uses a damped spring, not fixed easing curves. The default
// stiffness/damping pair is slightly overdamped so controls never overshoot.
// When reduced motion is active, callers use fade transitions instead.

export interface SpringConfig {
  stiffness: number;
  damping: number;
  mass: number;
  restDelta: number;
  restSpeed: number;
}

export const DEFAULT_SPRING: SpringConfig = {
  stiffness: 300,
  damping: 35,
  mass: 1,
  restDelta: 0.001,
  restSpeed: 0.001,
};

export const REDUCED_SPRING: SpringConfig = {
  stiffness: 800,
  damping: 60,
  mass: 1,
  restDelta: 0.001,
  restSpeed: 0.001,
};

export class Spring {
  private value: number;
  private velocity = 0;
  private target: number;
  private readonly config: SpringConfig;

  constructor(initial = 0, config: Partial<SpringConfig> = {}) {
    this.config = { ...DEFAULT_SPRING, ...config };
    this.value = initial;
    this.target = initial;
  }

  get current(): number {
    return this.value;
  }

  get velocityValue(): number {
    return this.velocity;
  }

  setTarget(target: number): void {
    this.target = target;
  }

  setValue(value: number): void {
    this.value = value;
    this.velocity = 0;
  }

  /** Advance the simulation by dt seconds using semi-implicit Euler. */
  step(dt: number): number {
    const clamped = Math.min(Math.max(dt, 0), 1 / 30);
    const { stiffness, damping, mass } = this.config;
    const force = -stiffness * (this.value - this.target);
    const dampingForce = -damping * this.velocity;
    const acceleration = (force + dampingForce) / mass;
    this.velocity += acceleration * clamped;
    this.value += this.velocity * clamped;
    return this.value;
  }

  isSettled(): boolean {
    return (
      Math.abs(this.value - this.target) < this.config.restDelta &&
      Math.abs(this.velocity) < this.config.restSpeed
    );
  }
}

/** Select the spring config for the current reduced-motion state. */
export function springConfigFor(reducedMotion: boolean): SpringConfig {
  return reducedMotion ? REDUCED_SPRING : DEFAULT_SPRING;
}

/** Svelte-compatible tweened-style store backed by the spring simulation. */
export function createSpringStore(initial = 0, config: Partial<SpringConfig> = {}) {
  const spring = new Spring(initial, config);
  let raf = 0;
  const subscribers = new Set<(value: number) => void>();

  const emit = () => {
    for (const fn of subscribers) fn(spring.current);
  };

  const tick = () => {
    if (spring.isSettled()) {
      raf = 0;
      return;
    }
    spring.step(1 / 60);
    emit();
    raf = requestAnimationFrame(tick);
  };

  return {
    subscribe(fn: (value: number) => void) {
      subscribers.add(fn);
      fn(spring.current);
      return () => subscribers.delete(fn);
    },
    set(target: number) {
      spring.setTarget(target);
      if (!raf && typeof requestAnimationFrame !== 'undefined') {
        raf = requestAnimationFrame(tick);
      }
    },
  };
}
