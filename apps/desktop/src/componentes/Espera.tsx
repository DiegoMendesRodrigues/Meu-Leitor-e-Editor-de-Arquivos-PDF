// SPDX-License-Identifier: GPL-3.0-or-later
import { LoaderCircle } from "lucide-react";

/** Ícone girando com a mensagem de espera. */
export default function Espera({ texto }: { texto: string }) {
  return (
    <div className="espera" role="status">
      <LoaderCircle size={40} aria-hidden />
      <p>{texto}</p>
    </div>
  );
}
