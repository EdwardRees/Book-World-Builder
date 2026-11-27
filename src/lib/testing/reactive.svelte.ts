// Test helper: a reactive props object for mounting a component and changing its props from the test.
export function reactive<T extends object>(value: T): T {
  const state = $state(value);
  return state;
}
