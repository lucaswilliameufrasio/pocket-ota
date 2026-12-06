<?php

namespace App\Http\Middleware;

use Closure;
use Illuminate\Http\Request;
use Symfony\Component\HttpFoundation\Response;

class EnsureAdminToken
{
    /**
     * The publish surface is closed unless OTA_ADMIN_TOKEN is set, so a
     * forgotten environment variable fails closed instead of open.
     */
    public function handle(Request $request, Closure $next): Response
    {
        $expected = (string) config('ota.admin_token');
        $given = (string) $request->bearerToken();

        if ($expected === '' || $given === '' || ! hash_equals($expected, $given)) {
            return response()->json(['message' => 'Unauthorized'], 401);
        }

        return $next($request);
    }
}
