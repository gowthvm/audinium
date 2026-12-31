import { describe, expect, it } from 'vitest';
import { DEFAULT_SPRING, Spring, springConfigFor } from './motion';

describe('Spring', () => {
  it('converges to the target', () => {
    const spring = new Spring(0);
    spring.setTarget(100);
    for (let i = 0; i < 600; i++) spring.step(1 / 60);
    expect(Math.abs(spring.current - 100)).toBeLessThan(0.01);
    expect(spring.isSettled()).toBe(true);
  });

  it('does not overshoot the target with default control tuning', () => {
    const spring = new Spring(0);
    spring.setTarget(100);
    let max = 0;
    for (let i = 0; i < 600; i++) {
      max = Math.max(max, spring.step(1 / 60));
    }
    expect(max).toBeLessThanOrEqual(100.001);
  });

  it('starts at the initial value and returns velocity', () => {
    const spring = new Spring(5);
    expect(spring.current).toBe(5);
    spring.setTarget(10);
    spring.step(1 / 60);
    expect(spring.velocityValue).toBeGreaterThan(0);
  });

  it('uses a stiffer spring in reduced-motion mode', () => {
    expect(springConfigFor(true).stiffness).toBeGreaterThan(DEFAULT_SPRING.stiffness);
    expect(springConfigFor(false)).toEqual(DEFAULT_SPRING);
  });
});
