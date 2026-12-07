<?php

namespace App\Console\Commands;

use App\Models\Release;
use Illuminate\Console\Command;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\Http;

/**
 * Removes bundles no release points at any more.
 *
 * Deleting a release is the rollback mechanism, so its artifact must survive
 * for a while after the row is gone: an operator who rolls back and then
 * re-publishes should not have to re-upload. The grace period is exactly that
 * window, and it is the only thing this command deletes — referenced bundles
 * are never touched, whatever their age.
 */
class PruneArtifacts extends Command
{
    protected $signature = 'ota:gc
        {--days=30 : keep unreferenced artifacts younger than this, in days}
        {--apply : delete instead of only reporting}';

    protected $description = 'Deleta artefatos sem release apontando para eles (dry-run por padrão)';

    public function handle(): int
    {
        $days = max(0, (int) $this->option('days'));
        $apply = (bool) $this->option('apply');
        $cutoff = Carbon::now()->subDays($days);

        $base = rtrim((string) (config('ota.artifacts_probe') ?? config('ota.artifacts_base')), '/');
        $token = (string) (config('ota.artifacts_token') ?: config('ota.admin_token'));

        if ($token === '') {
            $this->error('OTA_ARTS_TOKEN/OTA_ADMIN_TOKEN vazio: o artifactd recusa listar e apagar.');

            return self::FAILURE;
        }

        $listing = Http::withToken($token)->timeout(10)->get($base.'/artifacts');
        if (! $listing->successful()) {
            $this->error("artifactd respondeu {$listing->status()} ao listar artefatos.");

            return self::FAILURE;
        }

        /** @var array<int, array{sha256:string,size:int,last_modified:string}> $artifacts */
        $artifacts = $listing->json();
        $referenced = Release::query()->pluck('sha256')->flip();

        $kept = 0;
        $pending = 0;
        $deleted = 0;

        foreach ($artifacts as $artifact) {
            $sha256 = (string) $artifact['sha256'];

            if ($referenced->has($sha256)) {
                $kept++;

                continue;
            }

            $modified = Carbon::parse((string) $artifact['last_modified']);
            $age = (int) $modified->diffInDays(Carbon::now());

            if ($modified->greaterThan($cutoff)) {
                $pending++;
                $this->line("  mantido  {$this->short($sha256)}  {$artifact['size']} B  {$age}d  (dentro da carência)");

                continue;
            }

            if (! $apply) {
                $this->line("  apagaria {$this->short($sha256)}  {$artifact['size']} B  {$age}d");
                $deleted++;

                continue;
            }

            $response = Http::withToken($token)->timeout(10)->delete($base.'/artifacts/'.$sha256);
            if ($response->successful()) {
                $this->line("  apagado  {$this->short($sha256)}  {$artifact['size']} B  {$age}d");
                $deleted++;
            } else {
                $this->warn("  falhou   {$this->short($sha256)}  HTTP {$response->status()}");
            }
        }

        $this->newLine();
        $this->line(sprintf(
            '%d artefato(s): %d referenciado(s), %d órfão(s) %s, %d %s.',
            count($artifacts),
            $kept,
            $pending,
            'na carência',
            $deleted,
            $apply ? 'apagado(s)' : 'a apagar',
        ));

        if (! $apply && $deleted > 0) {
            $this->line('Dry-run: rode com --apply para apagar.');
        }

        return self::SUCCESS;
    }

    private function short(string $sha256): string
    {
        return substr($sha256, 0, 12);
    }
}
