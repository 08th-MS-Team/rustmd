// Sample documents imported as text by the tests.
declare module '*.md?raw' {
  const text: string;
  export default text;
}
