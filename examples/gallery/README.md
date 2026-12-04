# Рабочие примеры / Runnable examples

| Файл | Тема |
|---|---|
| [../linear-system.kalker](../linear-system.kalker) | Линейная система и проверка невязки |
| [polynomials.kalker](polynomials.kalker) | Численные корни и точные изолирующие интервалы |
| [statistics.kalker](statistics.kalker) | Линейная регрессия |
| [number-theory.kalker](number-theory.kalker) | Китайская теорема об остатках |
| [calculus.kalker](calculus.kalker) | Интеграл с точкой разбиения |
| [complex.kalker](complex.kalker) | Комплексные числа и главная ветвь логарифма |

```sh
kalker --run examples/gallery/statistics.kalker
kalker --check examples/gallery/calculus.kalker
```

SVG из терминала: `kalker "plotsvg([sin(x),cos(x)],x,-3,3)" > waves.svg`.
Все примеры можно править и запускать локально.
