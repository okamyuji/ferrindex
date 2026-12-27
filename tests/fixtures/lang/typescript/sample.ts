interface Shape {
  area(): number;
}

class Circle {
  radius(): number {
    return 1;
  }
}

function top(a: number): number {
  return a + 1;
}

class Hider {
  #hidden(): void {}
}
