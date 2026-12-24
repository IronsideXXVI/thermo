<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <title>Thermo</title>
  <desc>A physical Nest thermostat puck crafted as a pleated origami rosette in the main color with mountain-and-valley shaded folds, an active highlight quadrant, a recessed mirrored glass face, and a folded paper dial needle, with hard shadows.</desc>
  <defs>
    <linearGradient id="main" x1="0" y1="0" x2="1" y2="1">
      <stop stop-color="{{ icon_main }}"/>
      <stop offset="1" stop-color="{{ icon_main_end }}"/>
    </linearGradient>
    <path id="rosette" d="M 256.0 78.0 L 289.0 90.2 L 324.1 91.5 L 349.9 115.5 L 381.9 130.1 L 396.5 162.1 L 420.5 187.9 L 421.8 223.0 L 434.0 256.0 L 421.8 289.0 L 420.5 324.1 L 396.5 349.9 L 381.9 381.9 L 349.9 396.5 L 324.1 420.5 L 289.0 421.8 L 256.0 434.0 L 223.0 421.8 L 187.9 420.5 L 162.1 396.5 L 130.1 381.9 L 115.5 349.9 L 91.5 324.1 L 90.2 289.0 L 78.0 256.0 L 90.2 223.0 L 91.5 187.9 L 115.5 162.1 L 130.1 130.1 L 162.1 115.5 L 187.9 91.5 L 223.0 90.2 Z"/>
    <clipPath id="glass-face">
      <circle cx="256" cy="256" r="110.0"/>
    </clipPath>
  </defs>
  <g transform="translate(256 256) scale(1.2) translate(-256 -256)">
    <!-- Unified pleated rosette base with hard paper drop shadow (prevents subpixel seams). -->
    <use href="#rosette" fill="{{ icon_shadow }}" transform="translate(0 10)"/>
    <use href="#rosette" fill="url(#main)"/>
    <!-- Active warm heating quadrant in highlight mark. -->
    <path d="M 324.1 91.5 L 349.9 115.5 L 381.9 130.1 L 396.5 162.1 L 420.5 187.9 L 421.8 223.0 L 434.0 256.0 L 421.8 289.0 L 420.5 324.1 L 357.6 298.1 L 363.9 277.5 L 366.0 256.0 L 363.9 234.5 L 357.6 213.9 L 347.5 194.9 L 333.8 178.2 L 317.1 164.5 L 298.1 154.4 Z" fill="{{ icon_mark }}"/>
    <!-- Lit mountain folds (main ring). -->
    <g fill="{{ icon_paper }}" opacity="0.34">
      <path d="M 256.0 78.0 L 289.0 90.2 L 277.5 148.1 L 256.0 146.0 Z"/><path d="M 420.5 324.1 L 396.5 349.9 L 347.5 317.1 L 357.6 298.1 Z"/><path d="M 381.9 381.9 L 349.9 396.5 L 317.1 347.5 L 333.8 333.8 Z"/><path d="M 324.1 420.5 L 289.0 421.8 L 277.5 363.9 L 298.1 357.6 Z"/><path d="M 256.0 434.0 L 223.0 421.8 L 234.5 363.9 L 256.0 366.0 Z"/><path d="M 187.9 420.5 L 162.1 396.5 L 194.9 347.5 L 213.9 357.6 Z"/><path d="M 130.1 381.9 L 115.5 349.9 L 164.5 317.1 L 178.2 333.8 Z"/><path d="M 91.5 324.1 L 90.2 289.0 L 148.1 277.5 L 154.4 298.1 Z"/><path d="M 78.0 256.0 L 90.2 223.0 L 148.1 234.5 L 146.0 256.0 Z"/><path d="M 91.5 187.9 L 115.5 162.1 L 164.5 194.9 L 154.4 213.9 Z"/><path d="M 130.1 130.1 L 162.1 115.5 L 194.9 164.5 L 178.2 178.2 Z"/><path d="M 187.9 91.5 L 223.0 90.2 L 234.5 148.1 L 213.9 154.4 Z"/>
    </g>
    <!-- Lit mountain folds (active mark quadrant). -->
    <g fill="{{ icon_paper }}" opacity="0.25">
      <path d="M 324.1 91.5 L 349.9 115.5 L 317.1 164.5 L 298.1 154.4 Z"/><path d="M 381.9 130.1 L 396.5 162.1 L 347.5 194.9 L 333.8 178.2 Z"/><path d="M 420.5 187.9 L 421.8 223.0 L 363.9 234.5 L 357.6 213.9 Z"/><path d="M 434.0 256.0 L 421.8 289.0 L 363.9 277.5 L 366.0 256.0 Z"/>
    </g>
    <!-- Shaded valley folds across all pleats. -->
    <g fill="{{ icon_shadow }}" opacity="0.30">
      <path d="M 289.0 90.2 L 324.1 91.5 L 298.1 154.4 L 277.5 148.1 Z"/><path d="M 396.5 349.9 L 381.9 381.9 L 333.8 333.8 L 347.5 317.1 Z"/><path d="M 349.9 396.5 L 324.1 420.5 L 298.1 357.6 L 317.1 347.5 Z"/><path d="M 289.0 421.8 L 256.0 434.0 L 256.0 366.0 L 277.5 363.9 Z"/><path d="M 223.0 421.8 L 187.9 420.5 L 213.9 357.6 L 234.5 363.9 Z"/><path d="M 162.1 396.5 L 130.1 381.9 L 178.2 333.8 L 194.9 347.5 Z"/><path d="M 115.5 349.9 L 91.5 324.1 L 154.4 298.1 L 164.5 317.1 Z"/><path d="M 90.2 289.0 L 78.0 256.0 L 146.0 256.0 L 148.1 277.5 Z"/><path d="M 90.2 223.0 L 91.5 187.9 L 154.4 213.9 L 148.1 234.5 Z"/><path d="M 115.5 162.1 L 130.1 130.1 L 178.2 178.2 L 164.5 194.9 Z"/><path d="M 162.1 115.5 L 187.9 91.5 L 213.9 154.4 L 194.9 164.5 Z"/><path d="M 223.0 90.2 L 256.0 78.0 L 256.0 146.0 L 234.5 148.1 Z"/><path d="M 349.9 115.5 L 381.9 130.1 L 333.8 178.2 L 317.1 164.5 Z"/><path d="M 396.5 162.1 L 420.5 187.9 L 357.6 213.9 L 347.5 194.9 Z"/><path d="M 421.8 223.0 L 434.0 256.0 L 366.0 256.0 L 363.9 234.5 Z"/><path d="M 421.8 289.0 L 420.5 324.1 L 357.6 298.1 L 363.9 277.5 Z"/>
    </g>
    <!-- Recessed circular Nest mirrored glass center. -->
    <circle cx="256" cy="256" r="110.0" fill="{{ icon_body }}"/>
    <polygon points="130,130 340,130 130,340" fill="{{ icon_paper }}" opacity="0.08" clip-path="url(#glass-face)"/>
    <circle cx="256" cy="256" r="110.0" fill="none" stroke="{{ icon_shadow }}" stroke-opacity="0.45" stroke-width="5"/>
    <!-- Two-plane folded origami dial needle pointing toward the active pleats. -->
    <g transform="translate(0 7) rotate(45 256 256)">
      <polygon points="256,184 279,256 256,279 233,256" fill="{{ icon_shadow }}"/>
    </g>
    <g transform="rotate(45 256 256)">
      <polygon points="256,184 279,256 256,279 233,256" fill="{{ icon_paper }}"/>
      <polygon points="256,184 279,256 256,279" fill="{{ icon_shadow }}" opacity="0.26"/>
    </g>
    <!-- Center hub pin in highlight mark. -->
    <circle cx="256" cy="256" r="13" fill="{{ icon_shadow }}" opacity="0.35" transform="translate(0 2)"/>
    <circle cx="256" cy="256" r="13" fill="{{ icon_mark }}"/>
  </g>
</svg>
