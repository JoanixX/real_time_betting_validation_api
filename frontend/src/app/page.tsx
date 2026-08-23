// Página raíz que redirige a login o dashboard según auth
// Por ahora es un placeholder, se implementará después
export default function HomePage() {
  return (
    <main className="flex min-h-screen items-center justify-center">
      <div className="text-center">
        <h1 className="text-4xl font-bold tracking-tight">
          Motor de Validación de Apuestas
        </h1>
        <p className="mt-2 text-muted-foreground">
          Cliente de demostración del motor de validación en Rust
        </p>
      </div>
    </main>
  );
}