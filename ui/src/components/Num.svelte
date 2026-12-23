<script lang="ts">
  // A slider with a number box beside it, like AUD_2_SBD's: the name in bold
  // on the left, the value in a box on the right, the slider underneath. Drag
  // for feel, click the number and type for an exact value. The box always
  // shows the project's value unless you are typing in it, so opening a
  // project moves every control to that project's settings.
  let { label, value, min, max, step = 1, unit = '', digits = 1, tip = '', disabled = false, left = '', right = '', onchange }: {
    label: string; value: number; min: number; max: number; step?: number; unit?: string; digits?: number;
    tip?: string; disabled?: boolean; left?: string; right?: string; onchange: (v: number) => void;
  } = $props();

  let typing = $state(false);
  let text = $state('');
  let was = '';
  const shown = $derived(typing ? text : (isFinite(value) ? value.toFixed(digits) : ''));

  function commit() {
    if (!typing) return;
    typing = false;
    // nothing typed: the box shows a rounded value, which must not replace
    // the exact one just because it was clicked
    if (text === was) return;
    const v = parseFloat(text.replace(',', '.'));
    if (isFinite(v)) onchange(Math.min(max, Math.max(min, v)));
  }
</script>

<div class="num" title={tip} class:disabled>
  <div class="row top">
    <span class="lab">{label}</span>
    <span class="grow"></span>
    <span class="box">
      <input type="text" class="mono val" {disabled} value={shown} aria-label="{label} value"
        onfocus={(e) => { text = was = isFinite(value) ? value.toFixed(digits) : ''; typing = true; (e.target as HTMLInputElement).select(); }}
        oninput={(e) => (text = (e.target as HTMLInputElement).value)}
        onblur={commit}
        onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') { commit(); (e.target as HTMLInputElement).blur(); } if (e.key === 'Escape') { typing = false; (e.target as HTMLInputElement).blur(); } }} />
      {#if unit}<span class="unit muted">{unit}</span>{/if}
    </span>
  </div>
  <input type="range" {min} {max} {step} {value} {disabled} aria-label={label}
    oninput={(e) => onchange(parseFloat((e.target as HTMLInputElement).value))}
    onkeydown={(e) => e.stopPropagation()} />
  {#if left || right}
    <div class="row ends small muted"><span>{left}</span><span class="grow"></span><span>{right}</span></div>
  {/if}
</div>

<style>
  .num { display: flex; flex-direction: column; gap: 2px; }
  .num.disabled .lab { color: var(--muted); }
  .top { gap: 6px; }
  .lab { font-weight: 600; font-size: 12.5px; color: var(--text); }
  .box { display: inline-flex; align-items: center; gap: 4px; }
  .val { width: 84px; min-height: 26px; padding: 2px 6px; text-align: right; font-size: 12px; }
  .unit { font-size: 11px; min-width: 26px; }
  input[type=range] { height: 18px; margin: 0; }
  .ends { font-size: 10.5px; }
</style>
